use crate::{is_link, local_absolute_path, reject_link, Catalog, RuntimeScope, WorkspaceError};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use profile_vault::{Dpapi, Protector};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use uuid::Uuid;
use zeroize::Zeroizing;

pub const MAX_DRAFT_BYTES: usize = 16 * 1024;
pub const MAX_ATTACHMENT_INPUT: usize = 8 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 3 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 48 * 1024;
const MAX_ATTACHMENTS: usize = 4;
const MAX_DRAFT_STORAGE: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AttachmentKind {
    Image,
    Text,
}

impl AttachmentKind {
    fn sqlite(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Text => "text",
        }
    }

    fn parse(value: &str) -> Result<Self, WorkspaceError> {
        match value {
            "image" => Ok(Self::Image),
            "text" => Ok(Self::Text),
            _ => Err(WorkspaceError::Storage),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    pub id: String,
    pub name: String,
    pub kind: AttachmentKind,
    pub external: bool,
    pub size: u32,
    pub preview: String,
}

#[derive(Serialize)]
pub struct Draft {
    pub prompt: String,
    pub revision: u32,
    pub attachments: Vec<AttachmentInfo>,
}

pub struct DraftAttachment {
    pub info: AttachmentInfo,
    content: Zeroizing<Vec<u8>>,
}

impl DraftAttachment {
    pub fn from_file(
        scope: &RuntimeScope,
        path: &Path,
        protected: &[&Path],
    ) -> Result<Self, WorkspaceError> {
        if !local_absolute_path(path) {
            return Err(WorkspaceError::AttachmentPath);
        }
        for component in path.ancestors() {
            reject_link(component).map_err(|_| WorkspaceError::AttachmentPath)?;
        }
        let canonical = fs::canonicalize(path).map_err(|_| WorkspaceError::AttachmentPath)?;
        if !local_absolute_path(&canonical)
            || protected
                .iter()
                .any(|root| fs::canonicalize(root).is_ok_and(|root| canonical.starts_with(root)))
        {
            return Err(WorkspaceError::AttachmentPath);
        }
        let name = canonical
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(WorkspaceError::AttachmentPath)?;
        validate_name(name)?;
        let metadata =
            fs::symlink_metadata(&canonical).map_err(|_| WorkspaceError::AttachmentPath)?;
        if !metadata.is_file() || is_link(&metadata) {
            return Err(WorkspaceError::AttachmentPath);
        }
        if metadata.len() > MAX_ATTACHMENT_INPUT as u64 {
            return Err(WorkspaceError::AttachmentLimit);
        }
        let mut bytes = Zeroizing::new(Vec::new());
        File::open(&canonical)
            .map_err(|_| WorkspaceError::AttachmentPath)?
            .take((MAX_ATTACHMENT_INPUT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| WorkspaceError::AttachmentPath)?;
        let external = !canonical.starts_with(&scope.project_folder);
        Self::from_bytes(name, bytes, external)
    }

    pub fn from_browser(name: &str, data: &str) -> Result<Self, WorkspaceError> {
        validate_name(name)?;
        if data.len() > MAX_ATTACHMENT_INPUT.div_ceil(3) * 4 {
            return Err(WorkspaceError::AttachmentLimit);
        }
        let bytes = STANDARD
            .decode(data)
            .map_err(|_| WorkspaceError::AttachmentFormat)?;
        Self::from_bytes(name, Zeroizing::new(bytes), true)
    }

    fn from_bytes(
        name: &str,
        bytes: Zeroizing<Vec<u8>>,
        external: bool,
    ) -> Result<Self, WorkspaceError> {
        if bytes.is_empty() || bytes.len() > MAX_ATTACHMENT_INPUT {
            return Err(WorkspaceError::AttachmentLimit);
        }
        let (kind, content, preview) =
            if let Ok(format @ (ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP)) =
                image::guess_format(&bytes)
            {
                let (content, preview) = prepare_image(&bytes, format)?;
                (AttachmentKind::Image, Zeroizing::new(content), preview)
            } else {
                let ext = Path::new(name)
                    .extension()
                    .and_then(|part| part.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !matches!(
                    ext.as_str(),
                    "txt"
                        | "md"
                        | "csv"
                        | "json"
                        | "xml"
                        | "yaml"
                        | "yml"
                        | "toml"
                        | "rs"
                        | "js"
                        | "ts"
                        | "tsx"
                        | "jsx"
                        | "py"
                        | "php"
                        | "html"
                        | "css"
                        | "sql"
                        | "log"
                ) {
                    return Err(WorkspaceError::AttachmentFormat);
                }
                if bytes.len() > MAX_TEXT_BYTES {
                    return Err(WorkspaceError::AttachmentLimit);
                }
                let text =
                    std::str::from_utf8(&bytes).map_err(|_| WorkspaceError::AttachmentFormat)?;
                if credential_text(text) {
                    return Err(WorkspaceError::AttachmentPath);
                }
                if text.trim().is_empty()
                    || text
                        .chars()
                        .any(|ch| ch.is_control() && !matches!(ch, '\r' | '\n' | '\t'))
                {
                    return Err(WorkspaceError::AttachmentFormat);
                }
                let preview = text.chars().take(360).collect();
                (AttachmentKind::Text, bytes, preview)
            };
        Ok(Self {
            info: AttachmentInfo {
                id: Uuid::new_v4().to_string(),
                name: name.into(),
                kind,
                external,
                size: content.len() as u32,
                preview,
            },
            content,
        })
    }

    pub fn payload(&self) -> &[u8] {
        &self.content
    }
}

fn validate_name(name: &str) -> Result<(), WorkspaceError> {
    if name.is_empty() || name.len() > 380 || name.chars().any(|ch| {
        ch.is_control()
            || matches!(ch, '/' | '\\' | ':' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }) || credential_name(name)
    {
        return Err(WorkspaceError::AttachmentPath);
    }
    Ok(())
}

pub(crate) fn credential_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "auth.json" | "credentials.json" | "id_rsa" | "id_ed25519" | ".env"
    ) || lower.starts_with(".env.")
        || [".pem", ".key", ".pfx", ".p12"]
            .iter()
            .any(|suffix| lower.ends_with(suffix))
}

pub(crate) fn credential_text(text: &str) -> bool {
    text.contains("\"OPENAI_API_KEY\"")
        || (text.contains("\"access_token\"") && text.contains("\"refresh_token\""))
        || text
            .lines()
            .any(|line| line.starts_with("-----BEGIN ") && line.ends_with("PRIVATE KEY-----"))
}
fn prepare_image(source: &[u8], format: ImageFormat) -> Result<(Vec<u8>, String), WorkspaceError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(80 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(source), format);
    reader.limits(limits);
    let image = reader.decode().map_err(|error| {
        if matches!(error, image::ImageError::Limits(_)) {
            WorkspaceError::AttachmentLimit
        } else {
            WorkspaceError::AttachmentFormat
        }
    })?;
    let image = if image.width().max(image.height()) > 1920 {
        image.thumbnail(1920, 1920)
    } else {
        image
    };
    let original = png_bytes(&image)?;
    if original.len() > MAX_IMAGE_BYTES {
        return Err(WorkspaceError::AttachmentLimit);
    }
    let thumbnail = if image.width() > 180 || image.height() > 130 {
        png_bytes(&image.thumbnail(180, 130))?
    } else {
        original.clone()
    };
    Ok((
        original,
        format!("data:image/png;base64,{}", STANDARD.encode(thumbnail)),
    ))
}

fn png_bytes(image: &DynamicImage) -> Result<Vec<u8>, WorkspaceError> {
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| WorkspaceError::AttachmentFormat)?;
    Ok(png.into_inner())
}

pub struct DraftSubmission {
    pub attachments: Vec<DraftAttachment>,
    revision: u32,
}

impl DraftSubmission {
    pub fn revision(&self) -> u32 {
        self.revision
    }
}

fn read_prompt(
    connection: &Connection,
    scope: &RuntimeScope,
    slot: &str,
) -> Result<(Option<Vec<u8>>, u32), WorkspaceError> {
    Ok(connection
        .query_row(
            "SELECT prompt, revision FROM studio_drafts WHERE scope_id = ?1 AND slot = ?2",
            params![scope.id, slot],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .unwrap_or((None, 0)))
}

fn decrypt_text(data: &[u8]) -> Result<String, WorkspaceError> {
    let bytes = Dpapi.unprotect(data).map_err(|_| WorkspaceError::Storage)?;
    std::str::from_utf8(&bytes)
        .map(str::to_owned)
        .map_err(|_| WorkspaceError::Storage)
}

impl Catalog {
    pub fn read_draft(&self, scope: &RuntimeScope, slot: &str) -> Result<Draft, WorkspaceError> {
        let connection = self.connect()?;
        let (prompt, revision) = read_prompt(&connection, scope, slot)?;
        let mut query = connection.prepare(
            "SELECT id, name, kind, external, size, preview FROM studio_draft_attachments
             WHERE scope_id = ?1 AND slot = ?2 ORDER BY rowid",
        )?;
        let mut rows = query.query(params![scope.id, slot])?;
        let mut attachments = Vec::new();
        while let Some(row) = rows.next()? {
            attachments.push(AttachmentInfo {
                id: row.get(0)?,
                name: row.get(1)?,
                kind: AttachmentKind::parse(
                    row.get_ref(2)?
                        .as_str()
                        .map_err(|_| WorkspaceError::Storage)?,
                )?,
                external: row.get(3)?,
                size: row.get(4)?,
                preview: decrypt_text(&row.get::<_, Vec<u8>>(5)?)?,
            });
        }
        Ok(Draft {
            prompt: prompt
                .as_deref()
                .map(decrypt_text)
                .transpose()?
                .unwrap_or_default(),
            revision,
            attachments,
        })
    }

    pub fn save_draft(
        &self,
        scope: &RuntimeScope,
        slot: &str,
        revision: u32,
        prompt: &str,
    ) -> Result<u32, WorkspaceError> {
        if prompt.len() > MAX_DRAFT_BYTES {
            return Err(WorkspaceError::AttachmentLimit);
        }
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (previous, current) = read_prompt(&tx, scope, slot)?;
        if current != revision {
            return Err(WorkspaceError::DraftConflict);
        }
        if previous
            .as_deref()
            .map(decrypt_text)
            .transpose()?
            .as_deref()
            .unwrap_or_default()
            == prompt
        {
            return Ok(current);
        }
        let encrypted = (!prompt.is_empty())
            .then(|| Dpapi.protect(prompt.as_bytes()))
            .transpose()
            .map_err(|_| WorkspaceError::Storage)?;
        let next = current.checked_add(1).ok_or(WorkspaceError::Storage)?;
        tx.execute(
            "INSERT INTO studio_drafts (scope_id, slot, revision, prompt) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(scope_id, slot) DO UPDATE SET revision = excluded.revision, prompt = excluded.prompt",
            params![scope.id, slot, next, encrypted],
        )?;
        tx.commit()?;
        Ok(next)
    }

    pub fn add_draft_attachments(
        &self,
        scope: &RuntimeScope,
        slot: &str,
        attachments: Vec<DraftAttachment>,
    ) -> Result<Draft, WorkspaceError> {
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current: u32 = tx.query_row(
            "SELECT COUNT(*) FROM studio_draft_attachments WHERE scope_id = ?1 AND slot = ?2",
            params![scope.id, slot],
            |row| row.get(0),
        )?;
        let stored: u32 = tx.query_row("SELECT COALESCE(SUM(length(content) + length(preview)), 0) FROM studio_draft_attachments", [], |row| row.get(0))?;
        if current as usize + attachments.len() > MAX_ATTACHMENTS
            || stored as usize
                + attachments
                    .iter()
                    .map(|file| file.content.len() + file.info.preview.len())
                    .sum::<usize>()
                > MAX_DRAFT_STORAGE
        {
            return Err(WorkspaceError::AttachmentLimit);
        }
        for file in attachments {
            let bytes = Dpapi
                .protect(&file.content)
                .map_err(|_| WorkspaceError::Storage)?;
            let preview = Dpapi
                .protect(file.info.preview.as_bytes())
                .map_err(|_| WorkspaceError::Storage)?;
            tx.execute(
                "INSERT INTO studio_draft_attachments (id, scope_id, slot, name, kind, external, size, content, preview)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![file.info.id, scope.id, slot, file.info.name, file.info.kind.sqlite(), file.info.external, file.info.size, bytes, preview],
            )?;
        }
        tx.commit()?;
        self.read_draft(scope, slot)
    }

    pub fn remove_draft_attachment(
        &self,
        scope: &RuntimeScope,
        slot: &str,
        id: &str,
    ) -> Result<Draft, WorkspaceError> {
        self.connect()?.execute(
            "DELETE FROM studio_draft_attachments WHERE scope_id = ?1 AND slot = ?2 AND id = ?3",
            params![scope.id, slot, id],
        )?;
        self.read_draft(scope, slot)
    }

    pub fn draft_submission(
        &self,
        scope: &RuntimeScope,
        slot: &str,
        ids: &[String],
        share_external: bool,
    ) -> Result<DraftSubmission, WorkspaceError> {
        if ids.len() > MAX_ATTACHMENTS || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
            return Err(WorkspaceError::AttachmentLimit);
        }
        let mut connection = self.connect()?;
        let tx = connection.transaction()?;
        let (_, revision) = read_prompt(&tx, scope, slot)?;
        let mut attachments = Vec::new();
        let mut query = tx.prepare(
            "SELECT name, kind, external, size, content FROM studio_draft_attachments
             WHERE scope_id = ?1 AND slot = ?2 AND id = ?3",
        )?;
        for id in ids {
            let (name, kind, external, size, encrypted): (String, String, bool, u32, Vec<u8>) =
                query
                    .query_row(params![scope.id, slot, id], |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                        ))
                    })
                    .optional()?
                    .ok_or(WorkspaceError::AttachmentPath)?;
            if external && !share_external {
                return Err(WorkspaceError::AttachmentConsent);
            }
            let content = Dpapi
                .unprotect(&encrypted)
                .map_err(|_| WorkspaceError::Storage)?;
            attachments.push(DraftAttachment {
                info: AttachmentInfo {
                    id: id.clone(),
                    name,
                    kind: AttachmentKind::parse(&kind)?,
                    size,
                    external,
                    preview: String::new(),
                },
                content,
            });
        }
        Ok(DraftSubmission {
            attachments,
            revision,
        })
    }

    pub fn acknowledge_submission(
        &self,
        scope: &RuntimeScope,
        slot: &str,
        submission: &DraftSubmission,
    ) -> Result<(), WorkspaceError> {
        let mut connection = self.connect()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE studio_drafts SET prompt = NULL, revision = revision + 1 WHERE scope_id = ?1 AND slot = ?2 AND revision = ?3",
            params![scope.id, slot, submission.revision],
        )?;
        for file in &submission.attachments {
            tx.execute(
                "DELETE FROM studio_draft_attachments WHERE scope_id = ?1 AND slot = ?2 AND id = ?3",
                params![scope.id, slot, file.info.id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn attachment_temp_root(&self) -> Result<PathBuf, WorkspaceError> {
        reject_link(&self.root)?;
        let path = self.root.join("turn-files");
        reject_link(&path)?;
        profile_vault::private_dir(&path).map_err(|_| WorkspaceError::Storage)?;
        remove_stale_turn_files(&path, SystemTime::now());
        Ok(path)
    }
}

fn remove_stale_turn_files(root: &Path, now: SystemTime) {
    let Ok(directories) = fs::read_dir(root) else {
        return;
    };
    for entry in directories.flatten() {
        let name = entry.file_name();
        let Some(suffix) = name.to_str().and_then(|name| name.strip_prefix("image-")) else {
            continue;
        };
        if suffix.len() != 6 || !suffix.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        let expired = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        if !metadata.is_dir() || is_link(&metadata) || !expired {
            continue;
        }
        let Ok(children) = fs::read_dir(&path) else {
            continue;
        };
        let files = children
            .map(|file| {
                let file = file.ok()?;
                let name = file.file_name();
                let meta = fs::symlink_metadata(file.path()).ok()?;
                (matches!(name.to_str(), Some("0.png" | "1.png" | "2.png" | "3.png"))
                    && meta.is_file()
                    && !is_link(&meta))
                .then(|| file.path())
            })
            .collect::<Option<Vec<_>>>();
        if let Some(files) = files {
            for file in files {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_turn_cleanup_only_removes_generated_files_from_expired_directories() {
        let root = tempfile::tempdir().unwrap();
        let expired = root.path().join("image-ab1234");
        let unrelated = root.path().join("image-ab1235");
        fs::create_dir(&expired).unwrap();
        fs::create_dir(&unrelated).unwrap();
        fs::write(expired.join("0.png"), "fixture").unwrap();
        fs::write(unrelated.join("notes.txt"), "keep").unwrap();
        remove_stale_turn_files(root.path(), SystemTime::now());
        assert!(expired.exists());
        remove_stale_turn_files(
            root.path(),
            SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60),
        );
        assert!(!expired.exists());
        assert!(unrelated.join("notes.txt").exists());
    }

    #[test]
    fn attachments_reject_credentials_fake_images_and_oversized_rasters() {
        assert_eq!(
            DraftAttachment::from_browser("auth.json", "e30=").err(),
            Some(WorkspaceError::AttachmentPath)
        );
        assert_eq!(
            DraftAttachment::from_browser(
                "report.json",
                &STANDARD.encode(r#"{"OPENAI_API_KEY":"fixture"}"#)
            )
            .err(),
            Some(WorkspaceError::AttachmentPath)
        );
        assert_eq!(
            DraftAttachment::from_browser("image.png", &STANDARD.encode(b"wrong format")).err(),
            Some(WorkspaceError::AttachmentFormat)
        );
        let large = DynamicImage::new_rgb8(4097, 1);
        assert_eq!(
            DraftAttachment::from_browser(
                "large.png",
                &STANDARD.encode(png_bytes(&large).unwrap())
            )
            .err(),
            Some(WorkspaceError::AttachmentLimit)
        );
        let file = DraftAttachment::from_browser(
            "screen.png",
            &STANDARD.encode(png_bytes(&DynamicImage::new_rgb8(64, 32)).unwrap()),
        )
        .unwrap();
        assert!(file.info.kind == AttachmentKind::Image && file.info.external);
        assert!(file.info.preview.starts_with("data:image/png;base64,"));
    }

    #[test]
    #[cfg(windows)]
    fn draft_and_selected_attachments_are_scoped_encrypted_and_consumed_on_ack() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("project");
        fs::create_dir(&folder).unwrap();
        let catalog = Catalog::new(directory.path());
        let project = catalog.add_folder(&folder).unwrap().project;
        let scope = catalog
            .authorize_scope(&project.id, &Uuid::new_v4().to_string())
            .unwrap();
        let other_scope = catalog
            .authorize_scope(&project.id, &Uuid::new_v4().to_string())
            .unwrap();
        let local = folder.join("یادداشت.md");
        fs::write(&local, "fixture local text").unwrap();
        let internal = DraftAttachment::from_file(&scope, &local, &[]).unwrap();
        assert!(!internal.info.external);
        assert_eq!(
            DraftAttachment::from_file(&scope, &local, &[&folder]).err(),
            Some(WorkspaceError::AttachmentPath)
        );
        let external =
            DraftAttachment::from_browser("notes.txt", &STANDARD.encode(b"outside fixture file"))
                .unwrap();
        let external_id = external.info.id.clone();
        assert_eq!(catalog.save_draft(&scope, "", 0, "پیش‌نویس").unwrap(), 1);
        let written = catalog
            .add_draft_attachments(&scope, "", vec![internal, external])
            .unwrap();
        assert_eq!(written.attachments.len(), 2);

        let reopened = Catalog::new(directory.path());
        let restored = reopened.read_draft(&scope, "").unwrap();
        assert_eq!(restored.prompt, "پیش‌نویس");
        assert_eq!(restored.revision, 1);
        let ids = [external_id];
        assert_eq!(
            reopened
                .draft_submission(&other_scope, "", &ids, true)
                .err(),
            Some(WorkspaceError::AttachmentPath)
        );
        assert_eq!(
            reopened
                .draft_submission(&scope, "other-thread", &ids, true)
                .err(),
            Some(WorkspaceError::AttachmentPath)
        );
        assert_eq!(
            reopened.draft_submission(&scope, "", &ids, false).err(),
            Some(WorkspaceError::AttachmentConsent)
        );
        assert_eq!(
            reopened.save_draft(&scope, "", 0, "stale").err(),
            Some(WorkspaceError::DraftConflict)
        );
        let encrypted: Vec<u8> = reopened
            .connect()
            .unwrap()
            .query_row(
                "SELECT content FROM studio_draft_attachments WHERE id = ?1",
                [&ids[0]],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!encrypted
            .windows(b"outside fixture file".len())
            .any(|part| part == b"outside fixture file"));

        let sent = reopened.draft_submission(&scope, "", &ids, true).unwrap();
        assert_eq!(sent.attachments[0].payload(), b"outside fixture file");
        reopened.save_draft(&scope, "", 1, "new draft").unwrap();
        reopened.acknowledge_submission(&scope, "", &sent).unwrap();
        let remaining = reopened.read_draft(&scope, "").unwrap();
        assert_eq!(remaining.prompt, "new draft");
        assert_eq!(remaining.attachments.len(), 1);
        let removed = reopened
            .remove_draft_attachment(&scope, "", &remaining.attachments[0].id)
            .unwrap();
        assert!(removed.attachments.is_empty());
    }
}
