use std::collections::VecDeque;

const MAX_RETAINED_SCOPES: usize = 16;

/// In-memory latest-run cache, keyed by both project and authorized profile.
/// The caller retains the existing single-active-run gate and only inserts
/// when all previously cached runs are terminal; eviction cannot stop a job.
/// This is not a scheduler or a persistent history store.
pub(super) struct ScopedRuns<T> {
    entries: VecDeque<(String, String, T)>,
}

impl<T> Default for ScopedRuns<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }
}

impl<T> ScopedRuns<T> {
    pub(super) fn get(&self, project: &str, profile: &str) -> Option<&T> {
        self.entries
            .iter()
            .find(|(p, a, _)| p == project && a == profile)
            .map(|(_, _, run)| run)
    }

    pub(super) fn values(&self) -> impl Iterator<Item = &T> {
        self.entries.iter().map(|(_, _, run)| run)
    }

    pub(super) fn insert(&mut self, project: String, profile: String, run: T) {
        self.entries
            .retain(|(p, a, _)| p != &project || a != &profile);
        self.entries.push_back((project, profile, run));
        while self.entries.len() > MAX_RETAINED_SCOPES {
            self.entries.pop_front();
        }
    }
}

/// A poll already bound to a run ID must never receive a different run,
/// even when both runs use the same project and profile.
pub(super) fn matches_snapshot(
    requested_thread: Option<&str>,
    requested_run: Option<&str>,
    actual_thread: Option<&str>,
    actual_run: &str,
) -> bool {
    requested_thread.is_none_or(|id| actual_thread == Some(id))
        && requested_run.is_none_or(|id| id == actual_run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_scopes_separate_and_replaces_only_the_same_scope() {
        let mut runs = ScopedRuns::default();
        runs.insert("project-a".into(), "profile-a".into(), 1);
        runs.insert("project-b".into(), "profile-a".into(), 2);
        runs.insert("project-a".into(), "profile-b".into(), 3);
        assert_eq!(runs.get("project-a", "profile-a"), Some(&1));
        assert_eq!(runs.get("project-b", "profile-a"), Some(&2));
        assert_eq!(runs.get("project-a", "profile-b"), Some(&3));
        assert_eq!(runs.get("project-b", "profile-b"), None);
        runs.insert("project-a".into(), "profile-a".into(), 4);
        assert_eq!(runs.get("project-a", "profile-a"), Some(&4));
        assert_eq!(runs.get("project-b", "profile-a"), Some(&2));
        assert_eq!(runs.values().count(), 3);
    }

    #[test]
    fn bounds_the_terminal_cache_and_keeps_newest_entries() {
        let mut runs = ScopedRuns::default();
        for n in 0..=MAX_RETAINED_SCOPES {
            runs.insert(n.to_string(), "profile".into(), n);
        }
        assert_eq!(runs.values().count(), MAX_RETAINED_SCOPES);
        assert_eq!(runs.get("0", "profile"), None);
        assert_eq!(
            runs.get(&MAX_RETAINED_SCOPES.to_string(), "profile"),
            Some(&MAX_RETAINED_SCOPES)
        );
    }

    #[test]
    fn rejects_a_different_run_or_thread_when_polling() {
        assert!(matches_snapshot(None, None, None, "1"));
        assert!(matches_snapshot(Some("a"), Some("1"), Some("a"), "1"));
        assert!(!matches_snapshot(Some("a"), Some("1"), Some("a"), "2"));
        assert!(!matches_snapshot(Some("a"), None, Some("b"), "1"));
        assert!(!matches_snapshot(Some("a"), None, None, "1"));
    }
}
