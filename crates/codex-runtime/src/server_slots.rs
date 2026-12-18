//! Process-local App Server admission, independent of provider quota.
//! A canonical private home can have only one managed connection. A lease
//! lasts until its owning connection has shut down, including failed starts.
use std::{path::PathBuf, sync::Mutex};

pub(super) const MAX_SERVER_CONNECTIONS: usize = 4;
pub(super) static SERVER_SLOTS: ServerSlots = ServerSlots::new(MAX_SERVER_CONNECTIONS);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum AdmissionError {
    HomeBusy,
    Capacity,
    Poisoned,
}

pub(super) struct ServerSlots {
    capacity: usize,
    homes: Mutex<Vec<PathBuf>>,
}

impl ServerSlots {
    const fn new(capacity: usize) -> Self {
        Self {
            capacity,
            homes: Mutex::new(Vec::new()),
        }
    }

    /// Observe occupied leases without exposing home paths.
    pub(super) fn occupied(&self) -> Option<usize> {
        self.homes.lock().ok().map(|homes| homes.len())
    }

    /// The caller canonicalizes the home before admission. This is a
    /// process-local guard, not a filesystem lock or an OS sandbox.
    pub(super) fn acquire(&self, home: PathBuf) -> Result<ServerLease<'_>, AdmissionError> {
        let mut homes = self.homes.lock().map_err(|_| AdmissionError::Poisoned)?;
        if homes.contains(&home) {
            return Err(AdmissionError::HomeBusy);
        }
        if homes.len() >= self.capacity {
            return Err(AdmissionError::Capacity);
        }
        homes.push(home.clone());
        Ok(ServerLease { owner: self, home })
    }
}

pub(super) struct ServerLease<'a> {
    owner: &'a ServerSlots,
    home: PathBuf,
}

impl Drop for ServerLease<'_> {
    fn drop(&mut self) {
        // If a prior panic poisoned the lock, subsequent admission remains
        // fail-closed rather than allowing unmanaged connections to start.
        if let Ok(mut homes) = self.owner.homes.lock() {
            if let Some(index) = homes.iter().position(|home| home == &self.home) {
                homes.swap_remove(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        panic::{catch_unwind, AssertUnwindSafe},
        sync::{Arc, Barrier},
        thread,
    };

    #[test]
    fn one_connection_per_home_until_lease_is_dropped() {
        let slots = ServerSlots::new(4);
        let first = slots.acquire("home-a".into()).unwrap();
        assert_eq!(
            slots.acquire("home-a".into()).err(),
            Some(AdmissionError::HomeBusy)
        );
        let other = slots.acquire("home-b".into()).unwrap();
        drop(first);
        assert!(slots.acquire("home-a".into()).is_ok());
        drop(other);
    }

    #[test]
    fn capacity_is_bounded_and_released_after_cleanup() {
        let slots = ServerSlots::new(2);
        assert_eq!(slots.occupied(), Some(0));
        let first = slots.acquire("a".into()).unwrap();
        let second = slots.acquire("b".into()).unwrap();
        assert_eq!(slots.occupied(), Some(2));
        assert_eq!(
            slots.acquire("c".into()).err(),
            Some(AdmissionError::Capacity)
        );
        drop(second);
        let third = slots.acquire("c".into()).unwrap();
        assert_eq!(
            slots.acquire("d".into()).err(),
            Some(AdmissionError::Capacity)
        );
        drop((first, third));
        assert_eq!(slots.occupied(), Some(0));
        assert!(slots.acquire("d".into()).is_ok());
    }

    #[test]
    fn unwind_releases_lease_without_poisoning_admission_lock() {
        let slots = ServerSlots::new(1);
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _lease = slots.acquire("a".into()).unwrap();
            panic!("synthetic startup failure");
        }));
        assert!(result.is_err());
        assert!(slots.acquire("a".into()).is_ok());
    }

    #[test]
    fn simultaneous_claims_cannot_share_a_home() {
        let slots = Arc::new(ServerSlots::new(2));
        let start = Arc::new(Barrier::new(2));
        let attempted = Arc::new(Barrier::new(2));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let (slots, start, attempted) = (slots.clone(), start.clone(), attempted.clone());
                thread::spawn(move || {
                    start.wait();
                    let lease = slots.acquire("same".into());
                    attempted.wait();
                    lease.is_ok()
                })
            })
            .collect();
        let winners = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .filter(|won| *won)
            .count();
        assert_eq!(winners, 1);
        assert!(slots.acquire("same".into()).is_ok());
    }
}
