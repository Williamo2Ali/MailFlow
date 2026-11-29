use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use super::attachments::safe_join;
use super::schema;
use crate::error::AppError;

/// One stored attachment file, as the verifier needs it.
pub struct StoredFile {
    pub relative_path: String,
    pub size_bytes: i64,
}

/// One message about to be written to the archive.
///
/// Borrowed fields keep the job from copying every body twice; the writer owns
/// the SQL, so a caller never names a column.
pub struct NewMessage<'a> {
    pub account_id: &'a str,
    pub provider_id: &'a str,
    pub rfc_message_id: &'a str,
    pub in_reply_to: &'a str,
    pub references: &'a str,
    pub folder: &'a str,
    pub sender_name: &'a str,
    pub sender_addr: &'a str,
    pub recipients: &'a str,
    pub cc: &'a str,
    pub subject: &'a str,
    pub preview: &'a str,
    pub received_at: &'a str,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_important: bool,
    pub has_attachments: bool,
    pub label_ids: &'a str,
    pub body_text: &'a str,
    pub body_html: &'a str,
    pub links: &'a str,
    pub unsubscribe: &'a str,
    /// How the message was found: `messages`, `folder`, or `rule`.
    pub source: &'a str,
}

/// One attachment row about to be written.
pub struct NewAttachment<'a> {
    pub account_id: &'a str,
    pub provider_id: &'a str,
    pub attachment_id: &'a str,
    pub filename: &'a str,
    pub mime_type: &'a str,
    pub size_bytes: i64,
    pub is_inline: bool,
    pub sha256: &'a str,
    pub relative_path: &'a str,
    /// `metadata`, `stored`, `too_large`, or `failed`.
    pub state: &'a str,
    pub error: &'a str,
}

/// Where a folder crawl stands, so it can resume after a cancel or a crash.
#[derive(Debug, Clone, Default)]
pub struct FolderState {
    pub cursor: Option<String>,
    pub completed: bool,
    pub archived: i64,
}

/// The cursor update that belongs to the same transaction as a page's rows.
pub struct PageState<'a> {
    pub account_id: &'a str,
    /// Set when the page belongs to a folder crawl.
    pub folder: Option<&'a str>,
    /// Set when the page belongs to a sender rule.
    pub rule_id: Option<&'a str>,
    pub cursor: Option<&'a str>,
    pub completed: bool,
    pub archived: i64,
    pub error: Option<&'a str>,
}

/// One sender rule as Settings lists it.
#[derive(Debug, Clone)]
pub struct RuleRow {
    pub id: String,
    pub account_id: String,
    pub pattern: String,
    pub last_run_at: Option<String>,
    pub archived: i64,
    pub last_error: Option<String>,
}

/// One archived message, in the shape the `.mbox` writer needs.
pub struct ExportRow {
    pub account_id: String,
    pub provider_id: String,
    pub rfc_message_id: String,
    pub in_reply_to: String,
    pub references: String,
    pub folder: String,
    pub sender_name: String,
    pub sender_addr: String,
    pub recipients: String,
    pub cc: String,
    pub subject: String,
    pub received_at: String,
    pub body_text: String,
    pub body_html: String,
    pub archived_at: String,
}

/// One attachment as the export must describe it.
pub struct ExportAttachment {
    pub filename: String,
    pub mime_type: String,
    pub relative_path: String,
    pub state: String,
}

/// One archived message as the browser's list draws it.
pub struct ArchivedRow {
    pub account_id: String,
    pub provider_id: String,
    pub folder: String,
    pub sender_name: String,
    pub sender_addr: String,
    pub recipients: String,
    pub subject: String,
    pub preview: String,
    pub received_at: String,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_important: bool,
    pub has_attachments: bool,
    pub label_ids: String,
    pub source: String,
    pub archived_at: String,
}

/// One archived message with its body, for the reading pane.
pub struct ArchivedDetailRow {
    pub row: ArchivedRow,
    pub cc: String,
    pub rfc_message_id: String,
    pub body_text: String,
    pub body_html: String,
    pub links: String,
    pub unsubscribe: String,
}

/// One archived attachment, including whether its bytes survived.
pub struct ArchivedAttachmentRow {
    pub attachment_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub state: String,
}

/// The archive database and the folder it lives in.
///
/// SQL stays in this module: the commands and the job runner never build a
/// statement, so a second engine later means a second store, not a rewrite.
pub struct ArchiveStore {
    root: PathBuf,
    connection: Mutex<Connection>,
}

impl ArchiveStore {
    /// Opens an existing archive, creating the database when it is missing.
    pub fn open(root: &Path) -> Result<Self, AppError> {
        std::fs::create_dir_all(root.join("attachments"))
            .map_err(|error| io_error("create the archive folder", error))?;

        let connection = schema::open(&root.join("mailflow-archive.db"))?;
        Ok(Self {
            root: root.to_path_buf(),
            connection: Mutex::new(connection),
        })
    }

    /// Creates a brand-new archive. Refuses a folder that already holds one.
    pub fn create(root: &Path) -> Result<Self, AppError> {
        if root.join("mailflow-archive.db").exists() {
            return Err(AppError::Config(
                "That folder already holds a MailFlow archive. Open it instead.".into(),
            ));
        }
        std::fs::create_dir_all(root)
            .map_err(|error| io_error("create the archive folder", error))?;
        Self::open(root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn schema_version(&self) -> Result<i64, AppError> {
        let connection = self.connection.lock()?;
        Ok(schema::meta(&connection, "schema_version")?
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0))
    }

    pub fn max_attachment_bytes(&self) -> Result<i64, AppError> {
        let connection = self.connection.lock()?;
        Ok(schema::meta(&connection, "max_attachment_bytes")?
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(schema::DEFAULT_MAX_ATTACHMENT_BYTES))
    }

    pub fn set_max_attachment_bytes(&self, bytes: i64) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        schema::set_meta(&connection, "max_attachment_bytes", &bytes.to_string())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, AppError> {
        let connection = self.connection.lock()?;
        schema::meta(&connection, key)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        schema::set_meta(&connection, key, value)
    }

    pub fn message_count(&self) -> Result<i64, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection.query_row("SELECT COUNT(*) FROM archive_messages", [], |row| {
            row.get(0)
        })?)
    }

    /// Attachments whose bytes are actually on disk.
    pub fn stored_attachment_count(&self) -> Result<i64, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection.query_row(
            "SELECT COUNT(*) FROM archive_attachments WHERE state = 'stored'",
            [],
            |row| row.get(0),
        )?)
    }

    /// The measured size of the database plus its attachments, in bytes.
    pub fn stored_bytes(&self) -> Result<i64, AppError> {
        let connection = self.connection.lock()?;
        Ok(schema::meta(&connection, "archive_bytes")?
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0))
    }

    /// Measures the archive on disk and remembers the result.
    pub fn measure_size(&self) -> Result<i64, AppError> {
        let database = self.root.join("mailflow-archive.db");
        let mut total = std::fs::metadata(&database).map(|meta| meta.len()).unwrap_or(0);
        total += directory_size(&self.root.join("attachments"));

        let connection = self.connection.lock()?;
        schema::set_meta(&connection, "archive_bytes", &total.to_string())?;
        Ok(total as i64)
    }

    /// The last finished run: its finish time and its error, if any.
    pub fn last_run(&self) -> Result<Option<(String, String)>, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection
            .query_row(
                "SELECT finished_at, error FROM archive_runs
                 WHERE status != 'running'
                 ORDER BY started_at DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    /// Keeps the last 50 runs, so the log never grows without bound.
    pub fn prune_runs(&self) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "DELETE FROM archive_runs
             WHERE id NOT IN (
               SELECT id FROM archive_runs ORDER BY started_at DESC LIMIT 50
             )",
            [],
        )?;
        Ok(())
    }

    /// Every attachment row that claims to have bytes on disk.
    pub fn stored_files(&self) -> Result<Vec<StoredFile>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT relative_path, size_bytes FROM archive_attachments
             WHERE state = 'stored' AND relative_path != ''",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(StoredFile {
                relative_path: row.get(0)?,
                size_bytes: row.get(1)?,
            })
        })?;

        let mut files = Vec::new();
        for row in rows {
            files.push(row?);
        }
        Ok(files)
    }

    /// Records the account behind archived mail, without touching its first date.
    pub fn upsert_account(
        &self,
        account_id: &str,
        provider_kind: &str,
        email: &str,
        display_name: &str,
        at: &str,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO archive_accounts
               (account_id, provider_kind, email, display_name, first_archived_at, last_archived_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(account_id) DO UPDATE SET
               provider_kind = excluded.provider_kind,
               email = excluded.email,
               display_name = excluded.display_name,
               last_archived_at = excluded.last_archived_at",
            params![account_id, provider_kind, email, display_name, at],
        )?;
        Ok(())
    }

    /// Writes a page of messages in one transaction.
    ///
    /// A conflict refreshes the content and `last_seen_at`, never `archived_at`:
    /// the first time a message was saved is the fact the badge reports.
    ///
    /// The job writes through `write_page`, which adds the attachments and the
    /// cursor to the same transaction; this narrower form is the fixture the
    /// export test builds on.
    #[cfg(test)]
    pub fn upsert_messages(
        &self,
        rows: &[NewMessage<'_>],
        archived_at: &str,
    ) -> Result<(), AppError> {
        if rows.is_empty() {
            return Ok(());
        }

        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;
        for row in rows {
            insert_message(&transaction, row, archived_at)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Writes attachment metadata, keeping the date the row first appeared.
    pub fn upsert_attachments(&self, rows: &[NewAttachment<'_>]) -> Result<(), AppError> {
        if rows.is_empty() {
            return Ok(());
        }

        let now = Utc::now().to_rfc3339();
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;
        for row in rows {
            insert_attachment(&transaction, row, &now)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Commits one page: its messages, attachment metadata, and the new cursor.
    ///
    /// One transaction means a crash can lose at most the page in flight, never
    /// a row without its cursor or a cursor without its rows.
    pub fn write_page(
        &self,
        messages: &[NewMessage<'_>],
        attachments: &[NewAttachment<'_>],
        state: &PageState<'_>,
    ) -> Result<(), AppError> {
        let now = Utc::now().to_rfc3339();
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;

        for row in messages {
            insert_message(&transaction, row, &now)?;
        }
        for row in attachments {
            insert_attachment(&transaction, row, &now)?;
        }

        if let Some(folder) = state.folder {
            transaction.execute(
                "INSERT INTO archive_folder_state
                   (account_id, folder, cursor, completed, archived, last_run_at, last_error)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(account_id, folder) DO UPDATE SET
                   cursor = excluded.cursor,
                   completed = excluded.completed,
                   archived = excluded.archived,
                   last_run_at = excluded.last_run_at,
                   last_error = excluded.last_error",
                params![
                    state.account_id,
                    folder,
                    state.cursor.unwrap_or(""),
                    state.completed,
                    state.archived,
                    now,
                    state.error.unwrap_or(""),
                ],
            )?;
        }

        if let Some(rule_id) = state.rule_id {
            transaction.execute(
                "INSERT INTO archive_rule_state (rule_id, cursor, completed, archived, last_run_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(rule_id) DO UPDATE SET
                   cursor = excluded.cursor,
                   completed = excluded.completed,
                   archived = excluded.archived,
                   last_run_at = excluded.last_run_at",
                params![
                    rule_id,
                    state.cursor.unwrap_or(""),
                    state.completed,
                    state.archived,
                    now,
                ],
            )?;
        }

        transaction.commit()?;
        Ok(())
    }

    /// The provider ids in `ids` that the archive already holds.
    pub fn known_provider_ids(
        &self,
        account_id: &str,
        ids: &[String],
    ) -> Result<HashSet<String>, AppError> {
        if ids.is_empty() {
            return Ok(HashSet::new());
        }

        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT 1 FROM archive_messages WHERE account_id = ?1 AND provider_id = ?2",
        )?;

        let mut known = HashSet::new();
        for id in ids {
            let found: Option<i64> = statement
                .query_row(params![account_id, id], |row| row.get(0))
                .optional()?;
            if found.is_some() {
                known.insert(id.clone());
            }
        }
        Ok(known)
    }

    pub fn attachment_is_stored(
        &self,
        account_id: &str,
        provider_id: &str,
        attachment_id: &str,
    ) -> Result<bool, AppError> {
        let connection = self.connection.lock()?;
        let found: Option<i64> = connection
            .query_row(
                "SELECT 1 FROM archive_attachments
                 WHERE account_id = ?1 AND provider_id = ?2 AND attachment_id = ?3
                   AND state = 'stored'",
                params![account_id, provider_id, attachment_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn folder_state(&self, account_id: &str, folder: &str) -> Result<FolderState, AppError> {
        let connection = self.connection.lock()?;
        let row = connection
            .query_row(
                "SELECT cursor, completed, archived FROM archive_folder_state
                 WHERE account_id = ?1 AND folder = ?2",
                params![account_id, folder],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;

        Ok(match row {
            Some((cursor, completed, archived)) => FolderState {
                cursor: (!cursor.is_empty()).then_some(cursor),
                completed: completed != 0,
                archived,
            },
            None => FolderState::default(),
        })
    }

    pub fn set_folder_state(
        &self,
        account_id: &str,
        folder: &str,
        cursor: Option<&str>,
        completed: bool,
        archived: i64,
        error: Option<&str>,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO archive_folder_state
               (account_id, folder, cursor, completed, archived, last_run_at, last_error)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(account_id, folder) DO UPDATE SET
               cursor = excluded.cursor,
               completed = excluded.completed,
               archived = excluded.archived,
               last_run_at = excluded.last_run_at,
               last_error = excluded.last_error",
            params![
                account_id,
                folder,
                cursor.unwrap_or(""),
                completed,
                archived,
                Utc::now().to_rfc3339(),
                error.unwrap_or(""),
            ],
        )?;
        Ok(())
    }

    pub fn rule_state(&self, rule_id: &str) -> Result<FolderState, AppError> {
        let connection = self.connection.lock()?;
        let row = connection
            .query_row(
                "SELECT cursor, completed, archived FROM archive_rule_state WHERE rule_id = ?1",
                [rule_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;

        Ok(match row {
            Some((cursor, completed, archived)) => FolderState {
                cursor: (!cursor.is_empty()).then_some(cursor),
                completed: completed != 0,
                archived,
            },
            None => FolderState::default(),
        })
    }

    pub fn set_rule_state(
        &self,
        rule_id: &str,
        cursor: Option<&str>,
        completed: bool,
        archived: i64,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO archive_rule_state (rule_id, cursor, completed, archived, last_run_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(rule_id) DO UPDATE SET
               cursor = excluded.cursor,
               completed = excluded.completed,
               archived = excluded.archived,
               last_run_at = excluded.last_run_at",
            params![
                rule_id,
                cursor.unwrap_or(""),
                completed,
                archived,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn list_rules(&self) -> Result<Vec<RuleRow>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, account_id, pattern, last_run_at, archived, last_error
             FROM archive_rules ORDER BY created_at ASC",
        )?;
        let rows = statement.query_map([], read_rule)?;

        let mut rules = Vec::new();
        for row in rows {
            rules.push(row?);
        }
        Ok(rules)
    }

    pub fn rule(&self, id: &str) -> Result<Option<RuleRow>, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection
            .query_row(
                "SELECT id, account_id, pattern, last_run_at, archived, last_error
                 FROM archive_rules WHERE id = ?1",
                [id],
                read_rule,
            )
            .optional()?)
    }

    pub fn insert_rule(&self, account_id: &str, pattern: &str) -> Result<RuleRow, AppError> {
        let id = format!("rule_{}", Utc::now().timestamp_millis());
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO archive_rules (id, account_id, pattern, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, account_id, pattern, Utc::now().to_rfc3339()],
        )?;

        Ok(RuleRow {
            id,
            account_id: account_id.to_string(),
            pattern: pattern.to_string(),
            last_run_at: None,
            archived: 0,
            last_error: None,
        })
    }

    pub fn delete_rule(&self, id: &str) -> Result<(), AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM archive_rule_state WHERE rule_id = ?1", [id])?;
        transaction.execute("DELETE FROM archive_rules WHERE id = ?1", [id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Records the rule's own outcome, so Settings can explain a failed run.
    pub fn mark_rule(
        &self,
        id: &str,
        archived: i64,
        error: Option<&str>,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE archive_rules
             SET last_run_at = ?2, archived = archived + ?3, last_error = ?4
             WHERE id = ?1",
            params![id, Utc::now().to_rfc3339(), archived, error.unwrap_or("")],
        )?;
        Ok(())
    }

    pub fn begin_run(
        &self,
        id: &str,
        kind: &str,
        account_id: &str,
        target: &str,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO archive_runs (id, kind, account_id, target, status, started_at)
             VALUES (?1, ?2, ?3, ?4, 'running', ?5)",
            params![id, kind, account_id, target, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn finish_run(
        &self,
        id: &str,
        status: &str,
        archived: i64,
        skipped: i64,
        error: &str,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE archive_runs
             SET status = ?2, archived = ?3, skipped = ?4, error = ?5, finished_at = ?6
             WHERE id = ?1",
            params![
                id,
                status,
                archived,
                skipped,
                error,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Archived messages of one account, as the list badge reads them.
    pub fn marks(&self, account_id: &str) -> Result<Vec<(String, String)>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT provider_id, archived_at FROM archive_messages
             WHERE account_id = ?1 ORDER BY archived_at DESC",
        )?;
        let rows = statement.query_map([account_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut marks = Vec::new();
        for row in rows {
            marks.push(row?);
        }
        Ok(marks)
    }

    /// One page of the archive browser, newest saved first.
    ///
    /// `search` is a literal substring, matched with `instr` so a subject that
    /// contains `%` or `_` is not treated as a wildcard.
    pub fn archived_messages(
        &self,
        account_id: &str,
        folder: Option<&str>,
        search: &str,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ArchivedRow>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT account_id, provider_id, folder, sender_name, sender_addr, recipients,
                    subject, preview, received_at, is_read, is_starred, is_important,
                    has_attachments, label_ids, source, archived_at
             FROM archive_messages
             WHERE account_id = ?1
               AND (?2 = '' OR folder = ?2)
               AND (?3 = '' OR instr(lower(sender_name || ' ' || sender_addr || ' ' ||
                    subject || ' ' || preview || ' ' || body_text), lower(?3)) > 0)
             ORDER BY archived_at DESC, received_at DESC, provider_id ASC
             LIMIT ?4 OFFSET ?5",
        )?;

        let rows = statement.query_map(
            params![account_id, folder.unwrap_or(""), search.trim(), limit, offset],
            archived_row,
        )?;

        let mut messages = Vec::new();
        for row in rows {
            messages.push(row?);
        }
        Ok(messages)
    }

    /// How many archived messages the same filter matches.
    pub fn archived_count(
        &self,
        account_id: &str,
        folder: Option<&str>,
        search: &str,
    ) -> Result<i64, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection.query_row(
            "SELECT COUNT(*) FROM archive_messages
             WHERE account_id = ?1
               AND (?2 = '' OR folder = ?2)
               AND (?3 = '' OR instr(lower(sender_name || ' ' || sender_addr || ' ' ||
                    subject || ' ' || preview || ' ' || body_text), lower(?3)) > 0)",
            params![account_id, folder.unwrap_or(""), search.trim()],
            |row| row.get(0),
        )?)
    }

    /// One archived message and its body, or `None` when it was deleted.
    pub fn archived_message(
        &self,
        account_id: &str,
        provider_id: &str,
    ) -> Result<Option<ArchivedDetailRow>, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection
            .query_row(
                "SELECT account_id, provider_id, folder, sender_name, sender_addr, recipients,
                        subject, preview, received_at, is_read, is_starred, is_important,
                        has_attachments, label_ids, source, archived_at,
                        cc, rfc_message_id, body_text, body_html, links, unsubscribe
                 FROM archive_messages
                 WHERE account_id = ?1 AND provider_id = ?2",
                params![account_id, provider_id],
                |row| {
                    Ok(ArchivedDetailRow {
                        row: archived_row(row)?,
                        cc: row.get(16)?,
                        rfc_message_id: row.get(17)?,
                        body_text: row.get(18)?,
                        body_html: row.get(19)?,
                        links: row.get(20)?,
                        unsubscribe: row.get(21)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn archived_attachments(
        &self,
        account_id: &str,
        provider_id: &str,
    ) -> Result<Vec<ArchivedAttachmentRow>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT attachment_id, filename, mime_type, size_bytes, state
             FROM archive_attachments
             WHERE account_id = ?1 AND provider_id = ?2
             ORDER BY rowid",
        )?;

        let rows = statement.query_map(params![account_id, provider_id], |row| {
            Ok(ArchivedAttachmentRow {
                attachment_id: row.get(0)?,
                filename: row.get(1)?,
                mime_type: row.get(2)?,
                size_bytes: row.get(3)?,
                state: row.get(4)?,
            })
        })?;

        let mut attachments = Vec::new();
        for row in rows {
            attachments.push(row?);
        }
        Ok(attachments)
    }

    /// The bytes of one archived attachment, read only from the archive root.
    pub fn archived_attachment_file(
        &self,
        account_id: &str,
        provider_id: &str,
        attachment_id: &str,
    ) -> Result<Option<(String, std::path::PathBuf)>, AppError> {
        let connection = self.connection.lock()?;
        let found = connection
            .query_row(
                "SELECT filename, relative_path FROM archive_attachments
                 WHERE account_id = ?1 AND provider_id = ?2 AND attachment_id = ?3
                   AND state = 'stored' AND relative_path != ''
                 LIMIT 1",
                params![account_id, provider_id, attachment_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;

        Ok(found.and_then(|(filename, relative)| {
            safe_join(&self.root, &relative).map(|path| (filename, path))
        }))
    }

    /// Deletes one archived message and any attachment file no other row uses.
    pub fn delete_archived_message(
        &self,
        account_id: &str,
        provider_id: &str,
    ) -> Result<i64, AppError> {
        let paths = {
            let mut connection = self.connection.lock()?;
            let transaction = connection.transaction()?;

            let mut statement = transaction.prepare(
                "SELECT relative_path FROM archive_attachments
                 WHERE account_id = ?1 AND provider_id = ?2 AND relative_path != ''",
            )?;
            let rows = statement.query_map(params![account_id, provider_id], |row| {
                row.get::<_, String>(0)
            })?;
            let mut paths = Vec::new();
            for row in rows {
                paths.push(row?);
            }
            drop(statement);

            transaction.execute(
                "DELETE FROM archive_attachments WHERE account_id = ?1 AND provider_id = ?2",
                params![account_id, provider_id],
            )?;
            let removed = transaction.execute(
                "DELETE FROM archive_messages WHERE account_id = ?1 AND provider_id = ?2",
                params![account_id, provider_id],
            )?;
            transaction.commit()?;
            (paths, removed as i64)
        };

        self.remove_unreferenced(&paths.0)?;
        Ok(paths.1)
    }

    /// Empties one account's archive while keeping its rules, and resets the
    /// folder and rule cursors so a later backup can fill it again.
    pub fn clear_account(&self, account_id: &str) -> Result<(i64, i64), AppError> {
        let (paths, messages, attachments) = {
            let mut connection = self.connection.lock()?;
            let transaction = connection.transaction()?;

            let mut statement = transaction.prepare(
                "SELECT relative_path FROM archive_attachments
                 WHERE account_id = ?1 AND relative_path != ''",
            )?;
            let rows = statement.query_map([account_id], |row| row.get::<_, String>(0))?;
            let mut paths = Vec::new();
            for row in rows {
                paths.push(row?);
            }
            drop(statement);

            let messages: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM archive_messages WHERE account_id = ?1",
                [account_id],
                |row| row.get(0),
            )?;
            let attachments: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM archive_attachments WHERE account_id = ?1",
                [account_id],
                |row| row.get(0),
            )?;

            transaction.execute(
                "DELETE FROM archive_attachments WHERE account_id = ?1",
                [account_id],
            )?;
            transaction.execute(
                "DELETE FROM archive_messages WHERE account_id = ?1",
                [account_id],
            )?;
            transaction.execute(
                "DELETE FROM archive_folder_state WHERE account_id = ?1",
                [account_id],
            )?;
            transaction.execute(
                "DELETE FROM archive_rule_state
                 WHERE rule_id IN (SELECT id FROM archive_rules WHERE account_id = ?1)",
                [account_id],
            )?;
            transaction.execute(
                "UPDATE archive_rules
                 SET archived = 0, last_run_at = NULL, last_error = ''
                 WHERE account_id = ?1",
                [account_id],
            )?;
            transaction.execute(
                "DELETE FROM archive_runs WHERE account_id = ?1",
                [account_id],
            )?;
            transaction.execute(
                "DELETE FROM archive_accounts WHERE account_id = ?1",
                [account_id],
            )?;

            transaction.commit()?;
            (paths, messages, attachments)
        };

        self.remove_unreferenced(&paths)?;
        Ok((messages, attachments))
    }

    /// Deletes attachment blobs no remaining row points at.
    fn remove_unreferenced(&self, paths: &[String]) -> Result<(), AppError> {
        if paths.is_empty() {
            return Ok(());
        }

        let connection = self.connection.lock()?;
        for relative in paths.iter().collect::<HashSet<_>>() {
            let references: i64 = connection.query_row(
                "SELECT COUNT(*) FROM archive_attachments WHERE relative_path = ?1",
                [relative.as_str()],
                |row| row.get(0),
            )?;

            if references == 0 {
                if let Some(path) = safe_join(&self.root, relative) {
                    // The row is already gone; a file that cannot be removed is
                    // reported later by verify as an orphan, not hidden here.
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(())
    }

    /// One page of the export, oldest first.
    pub fn export_page(&self, offset: i64, limit: i64) -> Result<Vec<ExportRow>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT account_id, provider_id, rfc_message_id, in_reply_to, references_hdr,
                    folder, sender_name, sender_addr, recipients, cc, subject, received_at,
                    body_text, body_html, archived_at
             FROM archive_messages
             ORDER BY received_at ASC, provider_id ASC
             LIMIT ?1 OFFSET ?2",
        )?;

        let rows = statement.query_map(params![limit, offset], |row| {
            Ok(ExportRow {
                account_id: row.get(0)?,
                provider_id: row.get(1)?,
                rfc_message_id: row.get(2)?,
                in_reply_to: row.get(3)?,
                references: row.get(4)?,
                folder: row.get(5)?,
                sender_name: row.get(6)?,
                sender_addr: row.get(7)?,
                recipients: row.get(8)?,
                cc: row.get(9)?,
                subject: row.get(10)?,
                received_at: row.get(11)?,
                body_text: row.get(12)?,
                body_html: row.get(13)?,
                archived_at: row.get(14)?,
            })
        })?;

        let mut page = Vec::new();
        for row in rows {
            page.push(row?);
        }
        Ok(page)
    }

    pub fn export_attachments(
        &self,
        account_id: &str,
        provider_id: &str,
    ) -> Result<Vec<ExportAttachment>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT filename, mime_type, relative_path, state
             FROM archive_attachments
             WHERE account_id = ?1 AND provider_id = ?2 ORDER BY rowid",
        )?;

        let rows = statement.query_map(params![account_id, provider_id], |row| {
            Ok(ExportAttachment {
                filename: row.get(0)?,
                mime_type: row.get(1)?,
                relative_path: row.get(2)?,
                state: row.get(3)?,
            })
        })?;

        let mut attachments = Vec::new();
        for row in rows {
            attachments.push(row?);
        }
        Ok(attachments)
    }

    /// SQLite's own integrity check, as `"ok"` or `"damaged"`.
    pub fn integrity_check(&self) -> Result<String, AppError> {
        let connection = self.connection.lock()?;
        let result: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        Ok(if result.eq_ignore_ascii_case("ok") {
            "ok".into()
        } else {
            "damaged".into()
        })
    }

    /// Test-only access, so sibling modules can seed rows without a public API.
    #[cfg(test)]
    pub(crate) fn connection(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.connection.lock().expect("the archive connection")
    }
}

/// Maps the sixteen columns the list and the detail query share.
fn archived_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ArchivedRow> {
    Ok(ArchivedRow {
        account_id: row.get(0)?,
        provider_id: row.get(1)?,
        folder: row.get(2)?,
        sender_name: row.get(3)?,
        sender_addr: row.get(4)?,
        recipients: row.get(5)?,
        subject: row.get(6)?,
        preview: row.get(7)?,
        received_at: row.get(8)?,
        is_read: row.get(9)?,
        is_starred: row.get(10)?,
        is_important: row.get(11)?,
        has_attachments: row.get(12)?,
        label_ids: row.get(13)?,
        source: row.get(14)?,
        archived_at: row.get(15)?,
    })
}

fn insert_message(
    transaction: &rusqlite::Transaction<'_>,
    row: &NewMessage<'_>,
    archived_at: &str,
) -> Result<(), AppError> {
    transaction.execute(
        "INSERT INTO archive_messages
           (account_id, provider_id, rfc_message_id, in_reply_to, references_hdr,
            folder, sender_name, sender_addr, recipients, cc, subject, preview,
            received_at, is_read, is_starred, is_important, has_attachments,
            label_ids, body_text, body_html, links, unsubscribe, source,
            archived_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                 ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?24)
         ON CONFLICT(account_id, provider_id) DO UPDATE SET
           rfc_message_id = excluded.rfc_message_id,
           in_reply_to = excluded.in_reply_to,
           references_hdr = excluded.references_hdr,
           folder = excluded.folder,
           sender_name = excluded.sender_name,
           sender_addr = excluded.sender_addr,
           recipients = excluded.recipients,
           cc = excluded.cc,
           subject = excluded.subject,
           preview = excluded.preview,
           received_at = excluded.received_at,
           is_read = excluded.is_read,
           is_starred = excluded.is_starred,
           is_important = excluded.is_important,
           has_attachments = excluded.has_attachments,
           label_ids = excluded.label_ids,
           body_text = excluded.body_text,
           body_html = excluded.body_html,
           links = excluded.links,
           unsubscribe = excluded.unsubscribe,
           source = excluded.source,
           last_seen_at = excluded.last_seen_at",
        params![
            row.account_id,
            row.provider_id,
            row.rfc_message_id,
            row.in_reply_to,
            row.references,
            row.folder,
            row.sender_name,
            row.sender_addr,
            row.recipients,
            row.cc,
            row.subject,
            row.preview,
            row.received_at,
            row.is_read,
            row.is_starred,
            row.is_important,
            row.has_attachments,
            row.label_ids,
            row.body_text,
            row.body_html,
            row.links,
            row.unsubscribe,
            row.source,
            archived_at,
        ],
    )?;
    Ok(())
}

fn insert_attachment(
    transaction: &rusqlite::Transaction<'_>,
    row: &NewAttachment<'_>,
    now: &str,
) -> Result<(), AppError> {
    transaction.execute(
        "INSERT INTO archive_attachments
           (account_id, provider_id, attachment_id, filename, mime_type, size_bytes,
            is_inline, sha256, relative_path, state, error, archived_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(account_id, provider_id, attachment_id) DO UPDATE SET
           filename = excluded.filename,
           mime_type = excluded.mime_type,
           size_bytes = excluded.size_bytes,
           is_inline = excluded.is_inline,
           sha256 = excluded.sha256,
           relative_path = excluded.relative_path,
           state = excluded.state,
           error = excluded.error",
        params![
            row.account_id,
            row.provider_id,
            row.attachment_id,
            row.filename,
            row.mime_type,
            row.size_bytes,
            row.is_inline,
            row.sha256,
            row.relative_path,
            row.state,
            row.error,
            now,
        ],
    )?;
    Ok(())
}

fn read_rule(row: &rusqlite::Row<'_>) -> rusqlite::Result<RuleRow> {
    let last_run_at: String = row.get(3)?;
    let last_error: String = row.get(5)?;

    Ok(RuleRow {
        id: row.get(0)?,
        account_id: row.get(1)?,
        pattern: row.get(2)?,
        last_run_at: (!last_run_at.is_empty()).then_some(last_run_at),
        archived: row.get(4)?,
        last_error: (!last_error.is_empty()).then_some(last_error),
    })
}

pub fn io_error(context: &str, error: std::io::Error) -> AppError {
    AppError::State(format!("Could not {context}: {error}"))
}

/// Total size of every file below `path`, ignoring what cannot be read.
pub fn directory_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };

    let mut total = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += directory_size(&path);
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mailflow-archive-test-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn opening_twice_keeps_one_schema() {
        let root = temp_root("open-twice");
        let first = ArchiveStore::open(&root).expect("first open");
        assert_eq!(first.schema_version().unwrap(), 1);
        drop(first);

        let second = ArchiveStore::open(&root).expect("second open");
        assert_eq!(second.schema_version().unwrap(), 1);
        assert_eq!(
            second.max_attachment_bytes().unwrap(),
            schema::DEFAULT_MAX_ATTACHMENT_BYTES
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn create_refuses_a_folder_that_already_holds_an_archive() {
        let root = temp_root("create-refuses");
        ArchiveStore::create(&root).expect("first create");
        assert!(ArchiveStore::create(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_cap_is_stored_in_the_archive() {
        let root = temp_root("cap");
        let store = ArchiveStore::open(&root).unwrap();
        store.set_max_attachment_bytes(1024 * 1024).unwrap();
        assert_eq!(store.max_attachment_bytes().unwrap(), 1024 * 1024);
        drop(store);

        let reopened = ArchiveStore::open(&root).unwrap();
        assert_eq!(reopened.max_attachment_bytes().unwrap(), 1024 * 1024);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pruning_keeps_only_the_newest_fifty_runs() {
        let root = temp_root("prune");
        let store = ArchiveStore::open(&root).unwrap();
        {
            let connection = store.connection.lock().unwrap();
            for index in 0..60 {
                connection
                    .execute(
                        "INSERT INTO archive_runs (id, kind, status, started_at)
                         VALUES (?1, 'folder', 'done', ?2)",
                        [format!("run_{index}"), format!("2026-01-01T00:00:{index:02}")],
                    )
                    .unwrap();
            }
        }
        store.prune_runs().unwrap();
        let connection = store.connection.lock().unwrap();
        let left: i64 = connection
            .query_row("SELECT COUNT(*) FROM archive_runs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(left, 50);
        let newest: String = connection
            .query_row(
                "SELECT id FROM archive_runs ORDER BY started_at DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(newest, "run_59");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn browser_search_is_literal_and_scoped_to_one_account() {
        let root = temp_root("browser-search");
        let store = ArchiveStore::open(&root).unwrap();
        {
            let mut connection = store.connection();
            let transaction = connection.transaction().unwrap();
            let mut add = |account: &str, id: &str, folder: &str, subject: &str, archived: &str| {
                let row = NewMessage {
                    account_id: account,
                    provider_id: id,
                    rfc_message_id: "",
                    in_reply_to: "",
                    references: "",
                    folder,
                    sender_name: "Ada",
                    sender_addr: "ada@example.com",
                    recipients: "",
                    cc: "",
                    subject,
                    preview: "hello",
                    received_at: "2026-11-01T00:00:00Z",
                    is_read: false,
                    is_starred: false,
                    is_important: false,
                    has_attachments: false,
                    label_ids: "INBOX",
                    body_text: "the body",
                    body_html: "",
                    links: "[]",
                    unsubscribe: "",
                    source: "folder",
                };
                insert_message(&transaction, &row, archived).unwrap();
            };

            add("google_1", "m1", "inbox", "100% done", "2026-11-02T00:00:00Z");
            add("google_1", "m2", "inbox", "a_b plan", "2026-11-03T00:00:00Z");
            add("google_1", "m3", "sent", "plain note", "2026-11-01T00:00:00Z");
            add("google_2", "m4", "inbox", "100% done", "2026-11-04T00:00:00Z");
            transaction.commit().unwrap();
        }

        // "%" is a literal character here, not "match everything".
        let percent = store
            .archived_messages("google_1", None, "%", 10, 0)
            .unwrap();
        assert_eq!(percent.len(), 1);
        assert_eq!(percent[0].provider_id, "m1");

        // "_" is literal too, and the count follows the same filter.
        assert_eq!(store.archived_count("google_1", None, "_").unwrap(), 1);

        // A folder filter keeps the newest-saved first order.
        let inbox = store
            .archived_messages("google_1", Some("inbox"), "", 10, 0)
            .unwrap();
        assert_eq!(
            inbox.iter().map(|row| row.provider_id.as_str()).collect::<Vec<_>>(),
            vec!["m2", "m1"]
        );

        // Another account's identical subject never leaks into this one.
        assert_eq!(store.archived_count("google_1", None, "").unwrap(), 3);
        assert_eq!(store.archived_count("google_2", None, "").unwrap(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn deleting_a_copy_keeps_a_blob_another_copy_still_uses() {
        let root = temp_root("browser-delete");
        let store = ArchiveStore::open(&root).unwrap();
        let relative = "attachments/aa/bb/shared.bin";
        let file = root.join(relative);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"shared bytes").unwrap();

        {
            let mut connection = store.connection();
            let transaction = connection.transaction().unwrap();
            for id in ["m1", "m2"] {
                let message = NewMessage {
                    account_id: "google_1",
                    provider_id: id,
                    rfc_message_id: "",
                    in_reply_to: "",
                    references: "",
                    folder: "inbox",
                    sender_name: "Ada",
                    sender_addr: "ada@example.com",
                    recipients: "",
                    cc: "",
                    subject: "shared file",
                    preview: "hello",
                    received_at: "2026-11-01T00:00:00Z",
                    is_read: true,
                    is_starred: false,
                    is_important: false,
                    has_attachments: true,
                    label_ids: "INBOX",
                    body_text: "the body",
                    body_html: "",
                    links: "[]",
                    unsubscribe: "",
                    source: "folder",
                };
                insert_message(&transaction, &message, "2026-11-02T00:00:00Z").unwrap();

                let attachment = NewAttachment {
                    account_id: "google_1",
                    provider_id: id,
                    attachment_id: "att_1",
                    filename: "shared.bin",
                    mime_type: "application/octet-stream",
                    size_bytes: 12,
                    is_inline: false,
                    sha256: "aa",
                    relative_path: relative,
                    state: "stored",
                    error: "",
                };
                insert_attachment(&transaction, &attachment, "2026-11-02T00:00:00Z").unwrap();
            }
            transaction.commit().unwrap();
        }

        assert_eq!(
            store.delete_archived_message("google_1", "m1").unwrap(),
            1
        );
        assert!(file.exists(), "m2 still points at the shared blob");

        assert_eq!(
            store.delete_archived_message("google_1", "m2").unwrap(),
            1
        );
        assert!(!file.exists(), "the last reference removed the blob");
        assert!(store
            .archived_attachment_file("google_1", "m2", "att_1")
            .unwrap()
            .is_none());

        let _ = std::fs::remove_dir_all(&root);
    }
}
