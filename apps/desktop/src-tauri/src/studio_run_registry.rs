use std::collections::VecDeque;

const MAX_RETAINED_SCOPES: usize = 16;

/// In-memory latest-run cache, keyed by both project and authorized profile.
/// The caller supplies an eviction predicate: active and settling runs
/// cannot be replaced or evicted. The cache is bounded even when every
/// entry is protected. This is not a scheduler or persistent history store.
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

    /// Make the admission decision before modifying the cache. A predicate
    /// error or a fully protected cache leaves every existing entry intact.
    pub(super) fn try_insert(
        &mut self,
        project: String,
        profile: String,
        run: T,
        mut evictable: impl FnMut(&T) -> Result<bool, &'static str>,
    ) -> Result<(), &'static str> {
        let existing = self
            .entries
            .iter()
            .position(|(p, a, _)| p == &project && a == &profile);
        let victim = if let Some(index) = existing {
            if !evictable(&self.entries[index].2)? {
                return Err("turn-busy");
            }
            Some(index)
        } else if self.entries.len() >= MAX_RETAINED_SCOPES {
            let mut candidate = None;
            for (index, (_, _, cached)) in self.entries.iter().enumerate() {
                if evictable(cached)? {
                    candidate = Some(index);
                    break;
                }
            }
            Some(candidate.ok_or("turn-busy")?)
        } else {
            None
        };
        if let Some(index) = victim {
            self.entries.remove(index);
        }
        self.entries.push_back((project, profile, run));
        Ok(())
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
        runs.try_insert("project-a".into(), "profile-a".into(), 1, |_| Ok(true))
            .unwrap();
        runs.try_insert("project-b".into(), "profile-a".into(), 2, |_| Ok(true))
            .unwrap();
        runs.try_insert("project-a".into(), "profile-b".into(), 3, |_| Ok(true))
            .unwrap();
        assert_eq!(runs.get("project-a", "profile-a"), Some(&1));
        assert_eq!(runs.get("project-b", "profile-a"), Some(&2));
        assert_eq!(runs.get("project-a", "profile-b"), Some(&3));
        assert_eq!(runs.get("project-b", "profile-b"), None);
        runs.try_insert("project-a".into(), "profile-a".into(), 4, |_| Ok(true))
            .unwrap();
        assert_eq!(runs.get("project-a", "profile-a"), Some(&4));
        assert_eq!(runs.get("project-b", "profile-a"), Some(&2));
        assert_eq!(runs.values().count(), 3);
    }

    #[test]
    fn bounds_the_terminal_cache_and_keeps_newest_entries() {
        let mut runs = ScopedRuns::default();
        for n in 0..=MAX_RETAINED_SCOPES {
            runs.try_insert(n.to_string(), "profile".into(), n, |_| Ok(true))
                .unwrap();
        }
        assert_eq!(runs.values().count(), MAX_RETAINED_SCOPES);
        assert_eq!(runs.get("0", "profile"), None);
        assert_eq!(
            runs.get(&MAX_RETAINED_SCOPES.to_string(), "profile"),
            Some(&MAX_RETAINED_SCOPES)
        );
    }

    #[test]
    fn skips_protected_entries_and_rejects_replacement_of_active_scope() {
        let mut runs = ScopedRuns::default();
        for n in 0..MAX_RETAINED_SCOPES {
            runs.try_insert(n.to_string(), "profile".into(), n, |_| Ok(true))
                .unwrap();
        }
        assert_eq!(
            runs.try_insert("0".into(), "profile".into(), 99, |_| Ok(false)),
            Err("turn-busy")
        );
        runs.try_insert("new".into(), "profile".into(), 99, |n| Ok(*n != 0))
            .unwrap();
        assert_eq!(runs.get("0", "profile"), Some(&0));
        assert_eq!(runs.get("1", "profile"), None);
        assert_eq!(runs.get("new", "profile"), Some(&99));
        assert_eq!(runs.values().count(), MAX_RETAINED_SCOPES);
    }

    #[test]
    fn full_protected_cache_or_predicate_error_keeps_all_entries() {
        let mut runs = ScopedRuns::default();
        for n in 0..MAX_RETAINED_SCOPES {
            runs.try_insert(n.to_string(), "profile".into(), n, |_| Ok(false))
                .unwrap();
        }
        let before: Vec<_> = runs.values().copied().collect();
        assert_eq!(
            runs.try_insert("new".into(), "profile".into(), 99, |_| Ok(false)),
            Err("turn-busy")
        );
        assert_eq!(
            runs.try_insert("new".into(), "profile".into(), 99, |_| Err("storage")),
            Err("storage")
        );
        assert_eq!(runs.values().copied().collect::<Vec<_>>(), before);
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
