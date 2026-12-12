use super::{Exclusions, Limits, ProjectSearchResults, SearchError, MAX_RESULTS};
use crate::{git_review::viewable_text, is_link};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    path::Path,
};
use zeroize::Zeroizing;

const MAX_ENTRIES: usize = 32_000;
const MAX_DEPTH: usize = 36;
const MAX_IGNORE_BYTES: usize = 64 * 1024;
const MAX_IGNORE_LINES: usize = 2_000;

pub(super) fn walk(
    project: &Path,
    exclusions: &Exclusions,
    limits: &mut Limits,
    results: &mut ProjectSearchResults,
    scan: &mut impl FnMut(&Path, &mut Limits, &mut ProjectSearchResults),
) -> Result<(), SearchError> {
    let mut walk = Walk {
        project,
        exclusions,
        limits,
        results,
        scan,
        remaining: MAX_ENTRIES,
        matchers: Vec::new(),
    };
    walk.directory(project, 0)
}

struct Walk<'a, Scan> {
    project: &'a Path,
    exclusions: &'a Exclusions,
    limits: &'a mut Limits,
    results: &'a mut ProjectSearchResults,
    scan: &'a mut Scan,
    remaining: usize,
    matchers: Vec<Gitignore>,
}

impl<Scan: FnMut(&Path, &mut Limits, &mut ProjectSearchResults)> Walk<'_, Scan> {
    fn exhausted(&self) -> bool {
        self.limits.exhausted() || self.results.files.len() >= MAX_RESULTS
    }

    fn directory(&mut self, path: &Path, depth: usize) -> Result<(), SearchError> {
        if self.remaining == 0
            || depth > MAX_DEPTH
            || fs::canonicalize(path).ok().as_deref() != Some(path)
        {
            self.results.limited = true;
            return Ok(());
        }
        let matcher = match read_rules(path, self.limits) {
            Ok(matcher) => matcher,
            Err(_) => {
                self.results.limited = true;
                return Ok(());
            }
        };
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(_) if depth == 0 => return Err(SearchError::Read),
            Err(_) => {
                self.results.limited = true;
                return Ok(());
            }
        };
        let mut children = Vec::new();
        for entry in entries {
            if self.remaining == 0 || self.exhausted() {
                self.results.limited = true;
                break;
            }
            self.remaining -= 1;
            match entry {
                Ok(entry) => children.push(entry.path()),
                Err(_) => self.results.limited = true,
            }
        }
        children.sort();
        self.matchers.push(matcher);
        for child in children {
            if self.exhausted() {
                self.results.limited = true;
                break;
            }
            self.entry(&child, depth)?;
        }
        self.matchers.pop();
        Ok(())
    }

    fn entry(&mut self, path: &Path, depth: usize) -> Result<(), SearchError> {
        let Ok(relative) = path.strip_prefix(self.project) else {
            return Ok(());
        };
        if !self.exclusions.allows(relative) {
            return Ok(());
        }
        let info = match fs::symlink_metadata(path) {
            Ok(info) if !is_link(&info) => info,
            Ok(_) => return Ok(()),
            Err(_) => {
                self.results.limited = true;
                return Ok(());
            }
        };
        let ignored = self
            .matchers
            .iter()
            .rev()
            .map(|matcher| matcher.matched(path, info.is_dir()))
            .find(|result| !result.is_none())
            .is_some_and(|result| result.is_ignore());
        if ignored {
            return Ok(());
        }
        if info.is_dir() {
            self.directory(path, depth + 1)?;
        } else if info.is_file() {
            (self.scan)(path, self.limits, self.results);
        }
        Ok(())
    }
}

fn read_rules(directory: &Path, limits: &mut Limits) -> io::Result<Gitignore> {
    let path = directory.join(".gitignore");
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Gitignore::empty()),
        Err(error) => return Err(error),
        Ok(_) => (),
    }
    let remaining = super::MAX_TOTAL_BYTES
        .saturating_sub(limits.bytes)
        .min(MAX_IGNORE_BYTES);
    let (bytes, _) = read_verified(&path, remaining)
        .ok_or_else(|| io::Error::other("invalid local ignore file"))?;
    limits.bytes += bytes.len();
    let source = viewable_text(&bytes)
        .ok_or_else(|| io::Error::other("unsupported ignore file encoding"))?;
    let mut builder = GitignoreBuilder::new(directory);
    let mut lines = source.trim_start_matches('\u{feff}').lines();
    for line in lines.by_ref().take(MAX_IGNORE_LINES) {
        builder.add_line(None, line).map_err(io::Error::other)?;
    }
    if lines.next().is_some() {
        return Err(io::Error::other("ignore file exceeds the rule limit"));
    }
    builder.build().map_err(io::Error::other)
}

pub(super) fn open_verified(path: &Path) -> Option<(File, Metadata)> {
    let original = fs::symlink_metadata(path).ok()?;
    if !original.is_file() || is_link(&original) || fs::canonicalize(path).ok()?.as_path() != path {
        return None;
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file()
        || is_link(&metadata)
        || !matches_opened_file(&file, path, &metadata, &original)
    {
        return None;
    }
    Some((file, metadata))
}

pub(super) fn read_verified(path: &Path, limit: usize) -> Option<(Zeroizing<Vec<u8>>, Metadata)> {
    let (mut file, before) = open_verified(path)?;
    if before.len() > limit as u64 {
        return None;
    }
    let mut bytes = Zeroizing::new(Vec::new());
    (&mut file)
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    let after = file.metadata().ok()?;
    (bytes.len() <= limit
        && bytes.len() as u64 == before.len()
        && after.len() == before.len()
        && after.modified().ok() == before.modified().ok())
    .then_some((bytes, before))
}

#[cfg(windows)]
fn matches_opened_file(file: &File, path: &Path, _: &Metadata, _: &Metadata) -> bool {
    use std::os::windows::{ffi::OsStrExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_NAME_NORMALIZED, VOLUME_NAME_DOS,
    };
    let handle = file.as_raw_handle();
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // Both calls query the open handle. No bytes are read unless it still names
    // the expected project entry and has no hard links.
    if unsafe { GetFileInformationByHandle(handle, info.as_mut_ptr()) } == 0 {
        return false;
    }
    let info = unsafe { info.assume_init() };
    if info.nNumberOfLinks != 1 || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    let mut final_name = vec![0_u16; path.as_os_str().encode_wide().count() + 1];
    let used = unsafe {
        GetFinalPathNameByHandleW(
            handle,
            final_name.as_mut_ptr(),
            final_name.len() as u32,
            FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
        )
    } as usize;
    used != 0
        && used < final_name.len()
        && path
            .as_os_str()
            .encode_wide()
            .eq(final_name[..used].iter().copied())
}

#[cfg(unix)]
fn matches_opened_file(_: &File, path: &Path, opened: &Metadata, original: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    opened.nlink() == 1
        && opened.dev() == original.dev()
        && opened.ino() == original.ino()
        && fs::canonicalize(path).is_ok_and(|canonical| canonical == path)
}
