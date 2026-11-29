mod attachments;
pub mod export;
pub mod job;
mod schema;
mod store;
mod verify;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::Connection;

use crate::db::Database;
use crate::error::AppError;
use crate::models::{
    ArchiveDeleteResult, ArchiveJob, ArchiveMark, ArchiveOptions, ArchiveRule, ArchiveStatus,
    ArchiveVerify, ArchivedAttachment, ArchivedMessage, ArchivedMessageDetail, MailLink,
    Unsubscribe,
};
use store::{io_error, ArchiveStore};

/// The database file inside the archive root.
const ARCHIVE_DB: &str = "mailflow-archive.db";
/// The folder that holds attachment bytes beside the database.
const ATTACHMENTS_DIR: &str = "attachments";
/// Working-database key that remembers a chosen archive root.
const PATH_KEY: &str = "archive.path";

/// Owns the archive connection and the folder it points at.
///
/// The connection is opened lazily and dropped when the root changes, so a
/// missing drive never stops the app from starting.
pub struct ArchiveState {
    data_dir: PathBuf,
    inner: Mutex<Inner>,
    slot: JobSlot,
}

struct Inner {
    root: PathBuf,
    store: Option<Arc<ArchiveStore>>,
}

/// The single job slot: one backup at a time, with a cancel flag.
struct JobSlot {
    job: Mutex<Option<ArchiveJob>>,
    running: AtomicBool,
    cancel: AtomicBool,
}

impl ArchiveState {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            inner: Mutex::new(Inner {
                root: data_dir.join("archive"),
                store: None,
            }),
            slot: JobSlot {
                job: Mutex::new(None),
                running: AtomicBool::new(false),
                cancel: AtomicBool::new(false),
            },
        }
    }

    fn default_root(&self) -> PathBuf {
        self.data_dir.join("archive")
    }

    /// The archive root: the stored choice, or the default beside `mailflow.db`.
    fn resolve_root(&self, database: &Database) -> Result<PathBuf, AppError> {
        match database.setting(PATH_KEY)? {
            Some(path) if !path.trim().is_empty() => Ok(PathBuf::from(path)),
            _ => Ok(self.default_root()),
        }
    }

    /// Opens the archive, reusing the cached connection when the root is the same.
    fn open(&self, database: &Database) -> Result<Arc<ArchiveStore>, AppError> {
        let root = self.resolve_root(database)?;
        let mut inner = self.inner.lock()?;

        if let Some(store) = inner.store.as_ref() {
            if same_path(store.root(), &root) {
                return Ok(Arc::clone(store));
            }
        }

        // Drop the old handle before opening another root, so Windows releases
        // the previous database file.
        inner.store = None;
        let store = Arc::new(self.open_root(&root)?);
        inner.root = root;
        inner.store = Some(Arc::clone(&store));
        Ok(store)
    }

    fn open_root(&self, root: &Path) -> Result<ArchiveStore, AppError> {
        if !root.exists() {
            // Only the default folder is created implicitly. A chosen folder
            // that disappeared (an unplugged drive) is reported, never rebuilt
            // as an empty archive.
            if !same_path(root, &self.default_root()) {
                return Err(AppError::Config(format!(
                    "The archive folder is missing: {}",
                    root.display()
                )));
            }
            std::fs::create_dir_all(root)
                .map_err(|error| io_error("create the archive folder", error))?;
        }

        if !root.is_dir() {
            return Err(AppError::Config(format!(
                "The archive path is not a folder: {}",
                root.display()
            )));
        }

        let store = ArchiveStore::open(root)?;
        store.prune_runs()?;
        Ok(store)
    }

    /// Opens the archive for a job, or reports why it cannot be used.
    pub fn store(&self, database: &Database) -> Result<Arc<ArchiveStore>, AppError> {
        self.open(database)
    }

    /// Claims the one job slot and returns the job the interface will follow.
    pub fn begin_job(
        &self,
        kind: &str,
        account_id: &str,
        target: &str,
    ) -> Result<ArchiveJob, AppError> {
        if self
            .slot
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(AppError::State(
                "A backup is already running. Wait for it to finish or cancel it.".into(),
            ));
        }

        self.slot.cancel.store(false, Ordering::SeqCst);
        let job = ArchiveJob {
            id: format!("job_{}", Utc::now().timestamp_millis()),
            kind: kind.to_string(),
            status: "running".into(),
            account_id: account_id.to_string(),
            target: target.to_string(),
            processed: 0,
            archived: 0,
            skipped: 0,
            current: String::new(),
            started_at: Utc::now().to_rfc3339(),
        };

        *self.slot.job.lock()? = Some(job.clone());
        Ok(job)
    }

    pub fn current_job(&self) -> Option<ArchiveJob> {
        self.slot.job.lock().ok().and_then(|job| job.clone())
    }

    /// Raises the cancel flag. Returns false when nothing is running.
    pub fn cancel_job(&self) -> bool {
        if self.slot.running.load(Ordering::SeqCst) {
            self.slot.cancel.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn cancelled(&self) -> bool {
        self.slot.cancel.load(Ordering::SeqCst)
    }

    /// Updates the job the status query and the progress event share.
    pub fn update_progress(
        &self,
        processed: i64,
        archived: i64,
        skipped: i64,
        current: &str,
    ) -> Option<ArchiveJob> {
        let mut slot = self.slot.job.lock().ok()?;
        let job = slot.as_mut()?;
        job.processed = processed;
        job.archived = archived;
        job.skipped = skipped;
        job.current = current.to_string();
        Some(job.clone())
    }

    /// Ends the job, keeping its final numbers for the finished event.
    pub fn finish_job(&self, status: &str) -> Option<ArchiveJob> {
        self.slot.running.store(false, Ordering::SeqCst);
        self.slot.cancel.store(false, Ordering::SeqCst);

        let mut slot = self.slot.job.lock().ok()?;
        let job = slot.as_mut()?;
        job.status = status.to_string();
        job.current.clear();
        Some(job.clone())
    }

    /// Status never fails: an unavailable archive is a state the UI must show.
    pub fn status(&self, database: &Database) -> Result<ArchiveStatus, AppError> {
        let root = self.resolve_root(database)?;
        let path = root.display().to_string();

        let store = match self.open(database) {
            Ok(store) => store,
            Err(error) => {
                return Ok(ArchiveStatus {
                    path,
                    available: false,
                    schema_version: 0,
                    messages: 0,
                    attachments: 0,
                    stored_bytes: 0,
                    max_attachment_mb: (schema::DEFAULT_MAX_ATTACHMENT_BYTES / (1024 * 1024)) as u32,
                    last_run: None,
                    last_error: Some(error.to_string()),
                    job: self.current_job(),
                })
            }
        };

        let max_bytes = store.max_attachment_bytes()?;
        let last_run = store.last_run()?;

        // The size is measured once and then refreshed after each job, so a
        // render never walks a large attachments folder.
        let stored_bytes = if store.meta("archive_bytes")?.is_some() {
            store.stored_bytes()?
        } else {
            store.measure_size()?
        };

        Ok(ArchiveStatus {
            path,
            available: true,
            schema_version: store.schema_version()?,
            messages: store.message_count()?,
            attachments: store.stored_attachment_count()?,
            stored_bytes,
            max_attachment_mb: (max_bytes / (1024 * 1024)).max(1) as u32,
            last_run: last_run.as_ref().map(|(finished, _)| finished.clone()),
            last_error: last_run.and_then(|(_, error)| (!error.is_empty()).then_some(error)),
            job: self.current_job(),
        })
    }

    /// Refuses a change that would swap the database under a running job.
    pub fn ensure_idle(&self) -> Result<(), AppError> {
        if self.slot.running.load(Ordering::SeqCst) {
            return Err(AppError::State(
                "A backup is running. Wait for it to finish or cancel it first.".into(),
            ));
        }
        Ok(())
    }

    pub fn set_options(
        &self,
        database: &Database,
        options: ArchiveOptions,
    ) -> Result<ArchiveStatus, AppError> {
        self.ensure_idle()?;
        let megabytes = options.max_attachment_mb.clamp(1, 500);
        let store = self.open(database)?;
        store.set_max_attachment_bytes(i64::from(megabytes) * 1024 * 1024)?;
        drop(store);
        self.status(database)
    }

    /// Opens, creates, or moves the archive to `path`.
    pub fn move_to(
        &self,
        database: &Database,
        path: &str,
        mode: &str,
    ) -> Result<ArchiveStatus, AppError> {
        self.ensure_idle()?;
        let path = path.trim();
        if path.is_empty() {
            return Err(AppError::Config("Choose a folder for the archive.".into()));
        }

        let target = PathBuf::from(path);
        if !target.is_absolute() {
            return Err(AppError::Config(
                "The archive folder must be an absolute path.".into(),
            ));
        }

        let current = self.resolve_root(database)?;

        match mode {
            "open" => {
                if !target.join(ARCHIVE_DB).exists() {
                    return Err(AppError::Config(
                        "That folder does not contain a MailFlow archive. Create one instead."
                            .into(),
                    ));
                }
                // Validates the schema before the setting points at it.
                drop(ArchiveStore::open(&target)?);
            }
            "create" => {
                drop(ArchiveStore::create(&target)?);
            }
            "move" => move_archive(&current, &target)?,
            other => {
                return Err(AppError::Config(format!(
                    "Unknown archive action: {other}"
                )))
            }
        }

        database.set_setting(PATH_KEY, &target.display().to_string())?;

        {
            let mut inner = self.inner.lock()?;
            // Closing the handle first lets Windows delete the old folder.
            inner.store = None;
            inner.root = target.clone();
        }

        if mode == "move" {
            let _ = std::fs::remove_dir_all(&current);
        }

        self.status(database)
    }

    pub fn open_folder(&self, database: &Database) -> Result<(), AppError> {
        let root = self.resolve_root(database)?;
        if !root.is_dir() {
            return Err(AppError::Config(format!(
                "The archive folder is missing: {}",
                root.display()
            )));
        }
        open::that(&root).map_err(|_| AppError::State("Could not open the archive folder.".into()))
    }

    pub fn verify(&self, database: &Database) -> Result<ArchiveVerify, AppError> {
        let store = self.open(database)?;
        verify::run(&store)
    }

    /// One page of the local archive, newest saved first.
    pub fn archived_messages(
        &self,
        database: &Database,
        account_id: &str,
        folder: Option<&str>,
        search: &str,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ArchivedMessage>, AppError> {
        let store = self.open(database)?;
        Ok(store
            .archived_messages(account_id, folder, search, limit, offset)?
            .into_iter()
            .map(message_dto)
            .collect())
    }

    pub fn archived_count(
        &self,
        database: &Database,
        account_id: &str,
        folder: Option<&str>,
        search: &str,
    ) -> Result<i64, AppError> {
        let store = self.open(database)?;
        store.archived_count(account_id, folder, search)
    }

    /// One saved message and its body. `None` means it was deleted.
    pub fn archived_message(
        &self,
        database: &Database,
        account_id: &str,
        provider_id: &str,
    ) -> Result<Option<ArchivedMessageDetail>, AppError> {
        let store = self.open(database)?;
        let Some(detail) = store.archived_message(account_id, provider_id)? else {
            return Ok(None);
        };

        let links = serde_json::from_str::<Vec<MailLink>>(&detail.links).unwrap_or_default();
        let unsubscribe = serde_json::from_str::<Unsubscribe>(&detail.unsubscribe).ok();
        let attachments = store
            .archived_attachments(account_id, provider_id)?
            .into_iter()
            .map(|row| ArchivedAttachment {
                id: row.attachment_id,
                name: row.filename,
                mime_type: row.mime_type,
                size: row.size_bytes,
                state: row.state,
            })
            .collect();

        Ok(Some(ArchivedMessageDetail {
            message: message_dto(detail.row),
            cc: detail.cc,
            rfc_message_id: detail.rfc_message_id,
            body: detail.body_text,
            body_html: (!detail.body_html.trim().is_empty()).then_some(detail.body_html),
            links,
            unsubscribe,
            attachments,
        }))
    }

    /// Reads one archived attachment's bytes in Rust; the webview never sees a
    /// file path.
    pub fn archived_attachment(
        &self,
        database: &Database,
        account_id: &str,
        provider_id: &str,
        attachment_id: &str,
    ) -> Result<Option<(String, Vec<u8>)>, AppError> {
        let store = self.open(database)?;
        let Some((filename, path)) =
            store.archived_attachment_file(account_id, provider_id, attachment_id)?
        else {
            return Ok(None);
        };

        let bytes = std::fs::read(&path).map_err(|error| {
            AppError::State(format!(
                "Could not read the saved attachment \"{filename}\": {error}"
            ))
        })?;
        Ok(Some((filename, bytes)))
    }

    pub fn delete_archived_message(
        &self,
        database: &Database,
        account_id: &str,
        provider_id: &str,
    ) -> Result<i64, AppError> {
        self.ensure_idle()?;
        let store = self.open(database)?;
        let removed = store.delete_archived_message(account_id, provider_id)?;
        let _ = store.measure_size();
        Ok(removed)
    }

    pub fn clear_archived(
        &self,
        database: &Database,
        account_id: &str,
    ) -> Result<ArchiveDeleteResult, AppError> {
        self.ensure_idle()?;
        let store = self.open(database)?;
        let (messages, attachments) = store.clear_account(account_id)?;
        let _ = store.measure_size();
        Ok(ArchiveDeleteResult {
            messages,
            attachments,
        })
    }

    /// Deletes the archive's database and attachment folder, never any other
    /// file the person may keep in the same folder.
    pub fn delete_backup(&self, database: &Database) -> Result<(), AppError> {
        self.ensure_idle()?;
        let root = self.resolve_root(database)?;
        let database_file = root.join(ARCHIVE_DB);

        if !database_file.exists() {
            return Err(AppError::Config(
                "There is no archive to delete in that folder.".into(),
            ));
        }

        {
            let mut inner = self.inner.lock()?;
            // Closing the handle first lets Windows delete the files.
            inner.store = None;
        }

        std::fs::remove_file(&database_file)
            .map_err(|error| io_error("delete the archive database", error))?;

        let attachments = root.join(ATTACHMENTS_DIR);
        if attachments.is_dir() {
            std::fs::remove_dir_all(&attachments)
                .map_err(|error| io_error("delete the archive attachments", error))?;
        }

        // Only remove the root itself when it is empty (the default folder);
        // a chosen folder may hold the person's other files.
        if same_path(&root, &self.default_root()) {
            let _ = std::fs::remove_dir(&root);
        }

        database.set_setting(PATH_KEY, "")?;
        Ok(())
    }

    /// Every sender rule, for Settings.
    pub fn list_rules(&self, database: &Database) -> Result<Vec<ArchiveRule>, AppError> {
        let store = self.open(database)?;
        Ok(store.list_rules()?.into_iter().map(rule_dto).collect())
    }

    pub fn add_rule(
        &self,
        database: &Database,
        account_id: &str,
        pattern: &str,
    ) -> Result<ArchiveRule, AppError> {
        let store = self.open(database)?;
        Ok(rule_dto(store.insert_rule(account_id, pattern)?))
    }

    pub fn delete_rule(&self, database: &Database, rule_id: &str) -> Result<(), AppError> {
        let store = self.open(database)?;
        store.delete_rule(rule_id)
    }

    pub fn rule(
        &self,
        database: &Database,
        rule_id: &str,
    ) -> Result<Option<ArchiveRule>, AppError> {
        let store = self.open(database)?;
        Ok(store.rule(rule_id)?.map(rule_dto))
    }

    /// Archived provider ids for the row badge.
    ///
    /// A missing archive returns an empty list: the badge must never stop the
    /// inbox from rendering.
    pub fn marks(&self, database: &Database, account_id: &str) -> Result<Vec<ArchiveMark>, AppError> {
        let store = match self.open(database) {
            Ok(store) => store,
            Err(_) => return Ok(Vec::new()),
        };

        Ok(store
            .marks(account_id)?
            .into_iter()
            .map(|(provider_id, archived_at)| ArchiveMark {
                message_id: format!("{account_id}:{provider_id}"),
                archived_at,
            })
            .collect())
    }
}

fn message_dto(row: store::ArchivedRow) -> ArchivedMessage {
    let id = format!("{}:{}", row.account_id, row.provider_id);
    let label_ids = row
        .label_ids
        .split(',')
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(str::to_string)
        .collect();

    ArchivedMessage {
        id,
        account_id: row.account_id,
        folder: row.folder,
        sender: row.sender_name,
        address: row.sender_addr,
        recipients: row.recipients,
        subject: row.subject,
        preview: row.preview,
        received_at: row.received_at,
        unread: !row.is_read,
        starred: row.is_starred,
        important: row.is_important,
        attachment: row.has_attachments,
        label_ids,
        source: row.source,
        archived_at: row.archived_at,
    }
}

fn rule_dto(row: store::RuleRow) -> ArchiveRule {
    ArchiveRule {
        id: row.id,
        account_id: row.account_id,
        pattern: row.pattern,
        last_run_at: row.last_run_at,
        archived: row.archived,
        last_error: row.last_error,
    }
}

/// Copies the database with `VACUUM INTO` and every attachment, then proves the
/// copy before the caller switches to it.
fn move_archive(current: &Path, target: &Path) -> Result<(), AppError> {
    let source_db = current.join(ARCHIVE_DB);
    if !source_db.exists() {
        return Err(AppError::Config(
            "The current archive has no database to move.".into(),
        ));
    }

    if same_path(current, target) {
        return Err(AppError::Config(
            "The archive is already in that folder.".into(),
        ));
    }

    if target.starts_with(current) || current.starts_with(target) {
        return Err(AppError::Config(
            "Choose a folder outside the current archive.".into(),
        ));
    }

    if target.join(ARCHIVE_DB).exists() {
        return Err(AppError::Config(
            "That folder already holds a MailFlow archive. Open it instead.".into(),
        ));
    }

    std::fs::create_dir_all(target)
        .map_err(|error| io_error("create the new archive folder", error))?;

    {
        let connection = Connection::open(&source_db)?;
        connection.execute(
            "VACUUM INTO ?1",
            [target.join(ARCHIVE_DB).to_string_lossy().to_string()],
        )?;
    }

    copy_dir(&current.join(ATTACHMENTS_DIR), &target.join(ATTACHMENTS_DIR))?;

    let source = ArchiveStore::open(current)?;
    let copied = ArchiveStore::open(target)?;
    let source_counts = (source.message_count()?, source.stored_attachment_count()?);
    let copied_counts = (copied.message_count()?, copied.stored_attachment_count()?);

    if source_counts != copied_counts {
        return Err(AppError::State(
            "The copied archive did not match the original, so the old archive was kept.".into(),
        ));
    }

    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), AppError> {
    std::fs::create_dir_all(to).map_err(|error| io_error("create the attachments folder", error))?;

    let entries = match std::fs::read_dir(from) {
        Ok(entries) => entries,
        // No attachments folder yet is a valid, empty archive.
        Err(_) => return Ok(()),
    };

    for entry in entries {
        let entry = entry.map_err(|error| io_error("read the attachments folder", error))?;
        let path = entry.path();
        let destination = to.join(entry.file_name());

        if path.is_dir() {
            copy_dir(&path, &destination)?;
        } else {
            std::fs::copy(&path, &destination)
                .map_err(|error| io_error("copy an attachment", error))?;
        }
    }

    Ok(())
}

/// Compares two paths as the file system would, case-insensitively on Windows.
fn same_path(left: &Path, right: &Path) -> bool {
    if let (Ok(left), Ok(right)) = (
        std::fs::canonicalize(left),
        std::fs::canonicalize(right),
    ) {
        return left == right;
    }

    let normalize = |path: &Path| {
        path.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    normalize(left) == normalize(right)
}
