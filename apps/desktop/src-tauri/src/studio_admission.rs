//! Admission rules for explicitly requested, independent Studio tasks.
//! No account selection, quota observation, retries or dispatch. The caller
//! owns the registry lock and has already checked project/account ownership.
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Access {
    ReadOnly,
    Review,
    WorkspaceWrite,
    Full,
}

impl Access {
    pub(super) fn from_flags(review: bool, workspace_write: bool, full: bool) -> Self {
        if full {
            Self::Full
        } else if workspace_write {
            Self::WorkspaceWrite
        } else if review {
            Self::Review
        } else {
            Self::ReadOnly
        }
    }
}

pub(super) struct Claim<'a> {
    pub project: &'a str,
    pub scope: &'a str,
    pub folder: &'a Path,
    pub home: &'a Path,
    pub access: Access,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Block {
    Capacity,
    Scope,
    Project,
    ExclusiveAccess,
    InvalidPath,
}

impl Block {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Capacity => "turn-busy",
            Self::Scope => "turn-busy",
            Self::Project => "project-conflict",
            Self::ExclusiveAccess => "exclusive-access",
            Self::InvalidPath => "scope",
        }
    }
}

/// Compare complete path components, not string prefixes. Canonicalization
/// and local-directory validation are performed by the Workspace catalog.
/// Windows comparison is deliberately conservative about case. This is not
/// proof that hard links, shared Git metadata or future filesystem mutations
/// are isolated, nor a substitute for OS-level containment.
fn components(path: &Path) -> Option<Vec<String>> {
    if !path.is_absolute() {
        return None;
    }
    path.components()
        .map(|component| {
            let value = component.as_os_str().to_str()?;
            #[cfg(windows)]
            let value = value.to_lowercase();
            #[cfg(not(windows))]
            let value = value.to_owned();
            Some(value)
        })
        .collect()
}

fn overlaps(a: &[String], b: &[String]) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// Re-check for every admission while the run registry is locked. All
/// protected runs (including settling receipts) count against capacity.
/// Full Access and reviewed writes remain exclusive, even across roots.
/// An independent read-only candidate can only pass with a disjoint scope,
/// home and project folder and an explicitly configured positive limit.
pub(super) fn check<'a>(
    incoming: &Claim<'_>,
    active: impl IntoIterator<Item = &'a Claim<'a>>,
    limit: usize,
) -> Result<(), Block> {
    let folder = components(incoming.folder).ok_or(Block::InvalidPath)?;
    let home = components(incoming.home).ok_or(Block::InvalidPath)?;
    let mut occupied = 0usize;
    for run in active {
        occupied = occupied.saturating_add(1);
        let other_folder = components(run.folder).ok_or(Block::InvalidPath)?;
        let other_home = components(run.home).ok_or(Block::InvalidPath)?;
        if incoming.scope == run.scope || overlaps(&home, &other_home) {
            return Err(Block::Scope);
        }
        if incoming.project == run.project
            || overlaps(&folder, &other_folder)
            || overlaps(&folder, &other_home)
            || overlaps(&home, &other_folder)
        {
            return Err(Block::Project);
        }
        if incoming.access != Access::ReadOnly || run.access != Access::ReadOnly {
            return Err(Block::ExclusiveAccess);
        }
    }
    if occupied >= limit {
        return Err(Block::Capacity);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture {
        root: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            #[cfg(windows)]
            let root = PathBuf::from(r"C:\studio-fixture");
            #[cfg(not(windows))]
            let root = PathBuf::from("/studio-fixture");
            Self { root }
        }
        fn path(&self, relative: &str) -> PathBuf {
            self.root.join(relative)
        }
    }

    #[test]
    fn disjoint_projects_can_pass_future_capacity_but_not_current_single_slot() {
        let f = Fixture::new();
        let (a, b, ha, hb) = (
            f.path("projects/a"),
            f.path("projects/ab"),
            f.path("homes/a"),
            f.path("homes/b"),
        );
        let first = Claim {
            project: "a",
            scope: "a",
            folder: &a,
            home: &ha,
            access: Access::ReadOnly,
        };
        let second = Claim {
            project: "b",
            scope: "b",
            folder: &b,
            home: &hb,
            access: Access::ReadOnly,
        };
        assert_eq!(check(&second, [&first], 2), Ok(()));
        assert_eq!(check(&second, [&first], 1), Err(Block::Capacity));
        assert_eq!(check(&second, [], 0), Err(Block::Capacity));
        assert_eq!(check(&first, [], 1), Ok(()));
    }

    #[test]
    fn same_scope_and_nested_folders_are_never_independent() {
        let f = Fixture::new();
        let (a, b, ha, hb) = (
            f.path("projects/a"),
            f.path("projects/a/sub"),
            f.path("homes/a"),
            f.path("homes/b"),
        );
        let first = Claim {
            project: "a",
            scope: "a",
            folder: &a,
            home: &ha,
            access: Access::ReadOnly,
        };
        let shared_scope = Claim {
            project: "b",
            scope: "a",
            folder: &b,
            home: &hb,
            access: Access::ReadOnly,
        };
        let nested = Claim {
            project: "b",
            scope: "b",
            folder: &b,
            home: &hb,
            access: Access::ReadOnly,
        };
        assert_eq!(check(&shared_scope, [&first], 4), Err(Block::Scope));
        assert_eq!(check(&nested, [&first], 4), Err(Block::Project));
        assert_eq!(check(&first, [&nested], 4), Err(Block::Project));
        let shared_home = Claim {
            home: &ha,
            ..nested
        };
        assert_eq!(check(&shared_home, [&first], 4), Err(Block::Scope));
    }

    #[test]
    fn write_capable_tasks_require_exclusive_admission() {
        let f = Fixture::new();
        let (a, b, ha, hb) = (
            f.path("projects/a"),
            f.path("projects/b"),
            f.path("homes/a"),
            f.path("homes/b"),
        );
        for access in [Access::Review, Access::WorkspaceWrite, Access::Full] {
            let first = Claim {
                project: "a",
                scope: "a",
                folder: &a,
                home: &ha,
                access,
            };
            let second = Claim {
                project: "b",
                scope: "b",
                folder: &b,
                home: &hb,
                access: Access::ReadOnly,
            };
            assert_eq!(check(&second, [&first], 4), Err(Block::ExclusiveAccess));
            assert_eq!(check(&first, [&second], 4), Err(Block::ExclusiveAccess));
            assert_eq!(check(&first, [], 1), Ok(()));
        }
    }

    #[test]
    fn private_home_overlap_and_invalid_paths_fail_closed() {
        let f = Fixture::new();
        let (a, b, ha, hb) = (
            f.path("projects/a"),
            f.path("homes/a/sub"),
            f.path("homes/a"),
            f.path("homes/b"),
        );
        let first = Claim {
            project: "a",
            scope: "a",
            folder: &a,
            home: &ha,
            access: Access::ReadOnly,
        };
        let second = Claim {
            project: "b",
            scope: "b",
            folder: &b,
            home: &hb,
            access: Access::ReadOnly,
        };
        assert_eq!(check(&second, [&first], 4), Err(Block::Project));
        let invalid = Claim {
            folder: Path::new("relative"),
            ..second
        };
        assert_eq!(check(&invalid, [], 4), Err(Block::InvalidPath));
    }

    #[cfg(windows)]
    #[test]
    fn windows_case_variants_conflict() {
        let f = Fixture::new();
        let (a, b, ha, hb) = (
            f.path("Projects/A"),
            f.path("projects/a/Sub"),
            f.path("homes/a"),
            f.path("homes/b"),
        );
        let first = Claim {
            project: "a",
            scope: "a",
            folder: &a,
            home: &ha,
            access: Access::ReadOnly,
        };
        let second = Claim {
            project: "b",
            scope: "b",
            folder: &b,
            home: &hb,
            access: Access::ReadOnly,
        };
        assert_eq!(check(&second, [&first], 4), Err(Block::Project));
    }
}
