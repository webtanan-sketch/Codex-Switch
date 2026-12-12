use super::{
    entry_path, is_link, valid_hash, working_file, working_metadata, Area, ChangeStatus, Changes,
    GitReview, GitReviewError, NativeChange, MAX_FILE_BYTES,
};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, Metadata},
    time::{Duration, Instant, UNIX_EPOCH},
};

const SCAN_TIME: Duration = Duration::from_secs(8);
const MAX_COMPARISON_BYTES: u64 = 32 * 1024 * 1024;
const INTENT_TO_ADD: u32 = 1 << 29;

struct CachedFile<'a> {
    mode: &'a str,
    oid: &'a str,
    tag: &'a str,
    stage: u8,
    ctime: (u64, u32),
    mtime: (u64, u32),
    size: u64,
    flags: u32,
}

fn index_record<'a>(data: &'a str, debug: &str) -> Option<CachedFile<'a>> {
    let mut fields = data.split_ascii_whitespace();
    let (tag, mode, oid, stage) = (
        fields.next()?,
        fields.next()?,
        fields.next()?,
        fields.next()?,
    );
    if fields.next().is_some() || !valid_hash(oid) {
        return None;
    }
    let values = debug
        .lines()
        .find_map(|line| line.strip_prefix("  size: "))?;
    let (size, flags) = values.split_once("\tflags: ")?;
    let stage = stage.parse().ok()?;
    if stage > 3 {
        return None;
    }
    Some(CachedFile {
        mode,
        oid,
        tag,
        stage,
        ctime: read_index_time(debug, "  ctime: ")?,
        mtime: read_index_time(debug, "  mtime: ")?,
        size: size.parse().ok()?,
        flags: u32::from_str_radix(flags, 16).ok()?,
    })
}

fn read_index_time(debug: &str, prefix: &str) -> Option<(u64, u32)> {
    let value = debug.lines().find_map(|line| line.strip_prefix(prefix))?;
    let (seconds, nanos) = value.split_once(':')?;
    Some((seconds.parse().ok()?, nanos.parse().ok()?))
}

pub(super) fn collect_working(
    mut raw: &[u8],
    review: &GitReview,
    changes: &mut Changes,
) -> Result<bool, GitReviewError> {
    let index_file = fs::symlink_metadata(review.git_dir.join("index")).ok();
    if index_file
        .as_ref()
        .is_some_and(|meta| is_link(meta) || !meta.is_file())
    {
        return Err(GitReviewError::Worktree);
    }
    let index_time = index_file
        .as_ref()
        .and_then(timestamp)
        .map_or(0, |time| time.0);
    let deadline = Instant::now() + SCAN_TIME;
    let mut budget = MAX_COMPARISON_BYTES;
    let mut skipped = false;
    while !raw.is_empty() {
        if Instant::now() >= deadline {
            return Ok(true);
        }
        let end = raw
            .iter()
            .position(|byte| *byte == 0)
            .ok_or(GitReviewError::Read)?;
        let info = &raw[..end];
        raw = &raw[end + 1..];
        // Git emits path\0 followed by the index stat dump. The dump is not a
        // stable wire format, so stop rather than guessing if its shape changes.
        let end = raw
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'\n')
            .nth(4)
            .map(|(index, _)| index + 1)
            .ok_or(GitReviewError::Read)?;
        let debug = std::str::from_utf8(&raw[..end]).map_err(|_| GitReviewError::Read)?;
        raw = &raw[end..];
        let separator = info
            .iter()
            .position(|byte| *byte == b'\t')
            .ok_or(GitReviewError::Read)?;
        let record = std::str::from_utf8(&info[..separator]).map_err(|_| GitReviewError::Read)?;
        let record = index_record(record, debug).ok_or(GitReviewError::Read)?;
        let Some(path) = entry_path(&info[separator + 1..], &review.prefix) else {
            skipped = true;
            continue;
        };
        if record.tag == "S" || record.tag == "s" || record.tag == "h" || record.mode == "160000" {
            continue;
        }
        let entry = classify(review, path, record, index_time, &mut budget);
        match entry {
            Ok(Some(entry)) => {
                changes.insert((entry.area, entry.path.clone()), entry);
            }
            Ok(None) => (),
            Err(GitReviewError::Read) => skipped = true,
            Err(error) => return Err(error),
        }
    }
    Ok(skipped)
}

fn classify(
    review: &GitReview,
    path: String,
    file: CachedFile<'_>,
    index_time: u64,
    budget: &mut u64,
) -> Result<Option<NativeChange>, GitReviewError> {
    let regular = matches!(file.mode, "100644" | "100755");
    let status = if file.stage != 0 {
        ChangeStatus::Conflict
    } else {
        let metadata = working_metadata(&review.root, &path)?;
        match metadata.as_ref() {
            None => ChangeStatus::Removed,
            Some(meta) if regular && (is_link(meta) || !meta.is_file()) => {
                ChangeStatus::TypeChanged
            }
            Some(_) if file.flags & INTENT_TO_ADD != 0 => ChangeStatus::Added,
            Some(meta) if changed(review, &path, &file, meta, index_time, budget) => {
                ChangeStatus::Modified
            }
            Some(_) => return Ok(None),
        }
    };
    let before = (status != ChangeStatus::Added).then(|| file.oid.to_owned());
    Ok(Some(NativeChange {
        area: Area::Working,
        status,
        path,
        before,
        after: None,
        regular: regular && status != ChangeStatus::TypeChanged,
    }))
}

fn timestamp(meta: &Metadata) -> Option<(u64, u32)> {
    let time = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((time.as_secs(), time.subsec_nanos()))
}

#[cfg(windows)]
fn creation_timestamp(meta: &Metadata) -> Option<(u64, u32)> {
    let time = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((time.as_secs(), time.subsec_nanos()))
}

#[cfg(unix)]
fn creation_timestamp(meta: &Metadata) -> Option<(u64, u32)> {
    use std::os::unix::fs::MetadataExt;
    Some((
        meta.ctime().try_into().ok()?,
        meta.ctime_nsec().try_into().ok()?,
    ))
}

fn index_time_matches(actual: (u64, u32), indexed: (u64, u32)) -> bool {
    actual.0 == indexed.0 && (indexed.1 == 0 || actual.1 == indexed.1)
}

fn changed(
    review: &GitReview,
    path: &str,
    cached: &CachedFile<'_>,
    metadata: &Metadata,
    index_time: u64,
    budget: &mut u64,
) -> bool {
    #[cfg(unix)]
    if metadata.is_file() {
        use std::os::unix::fs::PermissionsExt;
        if (metadata.permissions().mode() & 0o100 != 0) != (cached.mode == "100755") {
            return true;
        }
    }
    let stat_matches = timestamp(metadata)
        .is_some_and(|mtime| mtime.0 < index_time && index_time_matches(mtime, cached.mtime))
        && creation_timestamp(metadata)
            .is_some_and(|ctime| index_time_matches(ctime, cached.ctime));
    if stat_matches && metadata.len() == cached.size {
        return false;
    }
    if metadata.len() > MAX_FILE_BYTES as u64 || metadata.len() > *budget {
        return true;
    }
    *budget -= metadata.len();
    let Ok(Some(bytes)) = working_file(&review.root, path) else {
        return true;
    };
    !matches_blob(&bytes, cached.oid)
}

fn matches_blob(bytes: &[u8], oid: &str) -> bool {
    let header = format!("blob {}\0", bytes.len());
    // SHA-1 is used only to compare bytes to an identifier in a SHA-1 Git index.
    // File handles shown to the renderer use SHA-256 independently.
    if oid.len() == 40 {
        let mut digest = Sha1::new();
        digest.update(header.as_bytes());
        digest.update(bytes);
        oid == format!("{:x}", digest.finalize())
    } else {
        let mut digest = Sha256::new();
        digest.update(header.as_bytes());
        digest.update(bytes);
        oid == format!("{:x}", digest.finalize())
    }
}
