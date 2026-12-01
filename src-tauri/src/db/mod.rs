use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Duration, Local, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;
use crate::models::{
    Account, AttachmentMeta, BlockedSender, Label, Mail, MailLink, NotificationSettings, SendReport,
    Unsubscribe,
};
use crate::providers;
use crate::providers::FetchedMessage;
use crate::providers::RemoteLabel;
use crate::time_format;

mod migrations;

/// Owns the single SQLite connection used by every command.
///
/// A mutex is enough: writes are short, and the frontend never talks to SQL
/// directly, so there is no concurrency to schedule beyond serializing calls.
pub struct Database {
    connection: Mutex<Connection>,
}

/// An account that talks to a real provider (never the bundled sample data).
#[derive(Debug, Clone)]
pub struct StoredAccount {
    pub id: String,
    pub kind: String,
    pub needs_reconnect: bool,
}

/// The Gmail draft behind a cached message, with the recipients the composer
/// needs to reopen it. Gmail's draft id is not the message id, so it is stored.
#[derive(Debug, Clone)]
pub struct DraftMeta {
    pub draft_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
}

/// The parts of a stored message needed to write it to a file.
#[derive(Debug, Clone)]
pub struct ExportMessage {
    pub subject: String,
    pub sender: String,
    pub address: String,
    pub received_at: String,
    pub preview: String,
    pub body: Option<String>,
}

/// One stored attachment, enough to name the saved file safely.
#[derive(Debug, Clone)]
pub struct StoredAttachment {
    pub filename: String,
}

/// One attachment of a message about to be archived.
#[derive(Debug, Clone)]
pub struct ArchiveAttachmentMeta {
    /// The cache row id, `"<message_id>:<index>"`, used when the provider gave
    /// no id of its own.
    pub attachment_id: String,
    /// The provider's id, which the download request needs.
    pub provider_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
}

/// A cached message in the shape the archive writer needs.
///
/// It is one row plus its attachments, read in a single call so archiving a
/// selection never scans the whole account.
#[derive(Debug, Clone)]
pub struct ArchiveSnapshot {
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
    pub label_ids: String,
    pub body_text: String,
    pub body_html: String,
    pub links: String,
    pub unsubscribe: String,
    pub attachments: Vec<ArchiveAttachmentMeta>,
}

/// Row shape before the display time is derived.
struct MessageRow {
    id: String,
    account_id: String,
    sender_name: String,
    sender_addr: String,
    recipients: String,
    sender_initials: String,
    avatar: Option<String>,
    tone: Option<String>,
    subject: String,
    preview: String,
    received_at: String,
    is_read: bool,
    is_starred: bool,
    is_important: bool,
    blocked: bool,
    has_attachments: bool,
    label: Option<String>,
    folder: String,
    body: Option<String>,
    body_html: Option<String>,
    label_ids: String,
    links: String,
    unsubscribe: Option<String>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut connection: Connection) -> Result<Self, AppError> {
        connection.execute_batch("PRAGMA journal_mode = WAL;")?;
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;

        migrations::apply(&mut connection)?;
        repair_legacy_bodies(&mut connection)?;
        providers::mock::seed_if_empty(&mut connection)?;

        // A real account always wins: leftover samples never appear next to it.
        connection.execute(
            "DELETE FROM accounts
             WHERE is_sample = 1
               AND EXISTS (SELECT 1 FROM accounts WHERE is_sample = 0)",
            [],
        )?;

        // The preview now ships two sample accounts. Remove the retired Hotmail
        // sample from databases seeded by an earlier build; real accounts never
        // use `acc_` ids, so this can only touch bundled data. Every dependent
        // table cascades from `accounts`.
        connection.execute(
            "DELETE FROM accounts WHERE id = 'acc_hotmail' AND is_sample = 1",
            [],
        )?;

        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    /// Lists accounts in the order they were added.
    pub fn list_accounts(&self) -> Result<Vec<Account>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT a.id,
                    a.provider_kind,
                    a.email,
                    a.display_name,
                    a.account_type,
                    COALESCE((SELECT SUM(m.unread) FROM mailboxes m WHERE m.account_id = a.id), 0),
                    a.needs_reconnect,
                    (SELECT s.last_error FROM sync_state s WHERE s.account_id = a.id)
             FROM accounts a
             ORDER BY a.rowid",
        )?;

        let rows = statement.query_map([], |row| {
            Ok(Account {
                id: row.get(0)?,
                kind: row.get(1)?,
                email: row.get(2)?,
                name: row.get(3)?,
                account_type: row.get(4)?,
                unread: row.get(5)?,
                needs_reconnect: row.get::<_, i64>(6)? != 0,
                sync_error: row.get(7)?,
            })
        })?;

        let mut accounts = Vec::new();
        for account in rows {
            accounts.push(account?);
        }
        Ok(accounts)
    }

    /// Accounts backed by a real provider, in the order they were added.
    pub fn real_accounts(&self) -> Result<Vec<StoredAccount>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, provider_kind, needs_reconnect
             FROM accounts
             WHERE is_sample = 0
             ORDER BY rowid",
        )?;

        let rows = statement.query_map([], |row| {
            Ok(StoredAccount {
                id: row.get(0)?,
                kind: row.get(1)?,
                needs_reconnect: row.get::<_, i64>(2)? != 0,
            })
        })?;

        let mut accounts = Vec::new();
        for account in rows {
            accounts.push(account?);
        }
        Ok(accounts)
    }

    /// Returns one account in the shape the frontend expects.
    pub fn account(&self, account_id: &str) -> Result<Option<Account>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT a.id,
                    a.provider_kind,
                    a.email,
                    a.display_name,
                    a.account_type,
                    COALESCE((SELECT SUM(m.unread) FROM mailboxes m WHERE m.account_id = a.id), 0),
                    a.needs_reconnect,
                    (SELECT s.last_error FROM sync_state s WHERE s.account_id = a.id)
             FROM accounts a
             WHERE a.id = ?1",
        )?;

        let mut rows = statement.query_map([account_id], |row| {
            Ok(Account {
                id: row.get(0)?,
                kind: row.get(1)?,
                email: row.get(2)?,
                name: row.get(3)?,
                account_type: row.get(4)?,
                unread: row.get(5)?,
                needs_reconnect: row.get::<_, i64>(6)? != 0,
                sync_error: row.get(7)?,
            })
        })?;

        match rows.next() {
            Some(account) => Ok(Some(account?)),
            None => Ok(None),
        }
    }

    /// Stores an account that just finished the OAuth flow.
    ///
    /// The first real account replaces the bundled sample accounts, so the
    /// interface stops pretending once real mail exists.
    pub fn upsert_oauth_account(
        &self,
        id: &str,
        kind: &str,
        email: &str,
        name: &str,
    ) -> Result<Account, AppError> {
        let mut connection = self.connection.lock()?;
        let account_type = if email.ends_with("@gmail.com") || email.ends_with("@googlemail.com") {
            "personal"
        } else {
            "work"
        };

        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM accounts WHERE is_sample = 1 OR id GLOB 'acc_*'",
            [],
        )?;
        // Real mail exists from now on, so the samples must never come back —
        // not even after the last real account is removed.
        transaction.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('samples_seeded', '1')",
            [],
        )?;
        transaction.execute(
            "INSERT INTO accounts
               (id, provider_kind, email, display_name, account_type, created_at, is_sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
             ON CONFLICT(provider_kind, email) DO UPDATE SET
               display_name = excluded.display_name,
               needs_reconnect = 0",
            params![
                id,
                kind,
                email,
                name,
                account_type,
                Local::now().to_rfc3339()
            ],
        )?;

        let account_id: String = transaction.query_row(
            "SELECT id FROM accounts WHERE provider_kind = ?1 AND email = ?2",
            params![kind, email],
            |row| row.get(0),
        )?;

        transaction.execute(
            "INSERT OR IGNORE INTO mailboxes (id, account_id, kind, name, unread)
             VALUES (?1, ?2, 'inbox', 'Inbox', 0)",
            params![format!("mb_{account_id}_inbox"), account_id],
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO sync_state (account_id) VALUES (?1)",
            params![account_id],
        )?;
        transaction.commit()?;

        drop(connection);

        self.account(&account_id)?
            .ok_or_else(|| AppError::InvalidData("account after sign-in".into()))
    }

    /// Refreshes the newest slice of one folder.
    ///
    /// Older pages loaded earlier stay cached: only messages inside the
    /// refreshed window that Gmail no longer returns are removed, so a routine
    /// refresh cannot throw away pages the person just loaded.
    pub fn replace_folder(
        &self,
        account_id: &str,
        folder: &str,
        messages: &[FetchedMessage],
        next_page_token: Option<&str>,
    ) -> Result<(), AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;

        // Starred and important are views over several folders, so they must
        // never prune: the same message also lives in Inbox, Sent, or another
        // folder.
        if folder != "starred" && folder != "important" {
            match messages
                .iter()
                .map(|message| message.received_at.as_str())
                .min()
            {
                Some(cutoff) => {
                    let kept: HashSet<String> = messages
                        .iter()
                        .map(|message| format!("{account_id}:{}", message.provider_id))
                        .collect();

                    let stale = {
                        let mut statement = transaction.prepare(
                            "SELECT id FROM messages
                             WHERE account_id = ?1 AND folder = ?2 AND received_at >= ?3",
                        )?;
                        let rows = statement
                            .query_map(params![account_id, folder, cutoff], |row| {
                                row.get::<_, String>(0)
                            })?;
                        rows.collect::<Result<Vec<_>, _>>()?
                    };

                    for id in stale {
                        if !kept.contains(&id) {
                            transaction
                                .execute("DELETE FROM messages WHERE id = ?1", params![id])?;
                        }
                    }
                }
                None => {
                    transaction.execute(
                        "DELETE FROM messages WHERE account_id = ?1 AND folder = ?2",
                        params![account_id, folder],
                    )?;
                }
            }
        }

        store_folder_messages(&transaction, account_id, messages)?;
        record_bounces(&transaction, account_id, messages)?;
        finish_folder(&transaction, account_id, folder, next_page_token)?;
        transaction.commit()?;

        Ok(())
    }

    /// Adds one older page of a folder to the cache.
    pub fn append_folder(
        &self,
        account_id: &str,
        folder: &str,
        messages: &[FetchedMessage],
        next_page_token: Option<&str>,
    ) -> Result<(), AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;

        store_folder_messages(&transaction, account_id, messages)?;
        record_bounces(&transaction, account_id, messages)?;
        finish_folder(&transaction, account_id, folder, next_page_token)?;
        transaction.commit()?;

        Ok(())
    }

    /// The Gmail page token for the next older slice of a folder.
    pub fn folder_cursor(
        &self,
        account_id: &str,
        folder: &str,
    ) -> Result<Option<String>, AppError> {
        let connection = self.connection.lock()?;
        let cursor: Option<Option<String>> = connection
            .query_row(
                "SELECT cursor FROM folder_state WHERE account_id = ?1 AND folder = ?2",
                params![account_id, folder],
                |row| row.get(0),
            )
            .optional()?;

        Ok(cursor.flatten().filter(|value| !value.is_empty()))
    }

    /// Whether any visible account still has older messages in this folder.
    pub fn has_more_messages(
        &self,
        account_id: Option<&str>,
        folder: &str,
    ) -> Result<bool, AppError> {
        let connection = self.connection.lock()?;
        let remaining: i64 = match account_id {
            Some(id) => connection.query_row(
                "SELECT COUNT(*) FROM folder_state
                 WHERE account_id = ?1 AND folder = ?2 AND cursor IS NOT NULL AND cursor <> ''",
                params![id, folder],
                |row| row.get(0),
            )?,
            None => connection.query_row(
                "SELECT COUNT(*) FROM folder_state f
                 JOIN accounts a ON a.id = f.account_id
                 WHERE f.folder = ?1
                   AND a.is_sample = 0
                   AND a.needs_reconnect = 0
                   AND f.cursor IS NOT NULL
                   AND f.cursor <> ''",
                params![folder],
                |row| row.get(0),
            )?,
        };

        Ok(remaining > 0)
    }

    pub fn mark_needs_reconnect(&self, account_id: &str, value: bool) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE accounts SET needs_reconnect = ?2 WHERE id = ?1",
            params![account_id, i64::from(value)],
        )?;
        Ok(())
    }

    pub fn mark_sync_error(&self, account_id: &str, message: Option<&str>) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE sync_state SET last_error = ?2 WHERE account_id = ?1",
            params![account_id, message],
        )?;
        Ok(())
    }

    pub fn last_sync(
        &self,
        account_id: &str,
        folder: &str,
    ) -> Result<Option<DateTime<Utc>>, AppError> {
        let connection = self.connection.lock()?;
        let value: Option<String> = connection
            .query_row(
                "SELECT last_sync_at FROM folder_state WHERE account_id = ?1 AND folder = ?2",
                params![account_id, folder],
                |row| row.get(0),
            )
            .optional()?;

        Ok(value
            .and_then(|text| DateTime::parse_from_rfc3339(&text).ok())
            .map(|moment| moment.with_timezone(&Utc)))
    }

    /// Reads one working-database setting, such as the archive path.
    pub fn setting(&self, key: &str) -> Result<Option<String>, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// Writes one working-database setting, replacing an older value.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Reads the notification choices, falling back to the defaults when a key
    /// is missing or holds a value this build does not understand.
    pub fn notification_settings(&self) -> Result<NotificationSettings, AppError> {
        let scope = match self.setting("notify.scope")?.as_deref() {
            Some("inbox") => "inbox",
            Some("spam") => "spam",
            _ => "inbox_spam",
        };
        Ok(NotificationSettings {
            desktop: self.setting("notify.desktop")?.as_deref() != Some("0"),
            preview: self.setting("notify.preview")?.as_deref() != Some("0"),
            scope: scope.to_string(),
            background: self.setting("notify.background")?.as_deref() != Some("0"),
        })
    }

    /// Saves the notification choices. `scope` is checked here, not only in the
    /// dialog, so no caller can store a value the toast path cannot interpret.
    pub fn set_notification_settings(&self, settings: &NotificationSettings) -> Result<(), AppError> {
        if !matches!(settings.scope.as_str(), "inbox_spam" | "inbox" | "spam") {
            return Err(AppError::InvalidData(format!(
                "Unknown notification scope: {}",
                settings.scope
            )));
        }
        self.set_setting("notify.desktop", if settings.desktop { "1" } else { "0" })?;
        self.set_setting("notify.preview", if settings.preview { "1" } else { "0" })?;
        self.set_setting("notify.scope", &settings.scope)?;
        self.set_setting(
            "notify.background",
            if settings.background { "1" } else { "0" },
        )?;
        Ok(())
    }

    /// Which of these message ids have never been announced by a toast.
    ///
    /// SQLite caps the number of bound parameters per statement, so the ids are
    /// checked in batches; the answer keeps the caller's order, which keeps a
    /// toast's message order stable.
    pub fn unnotified_messages(&self, ids: &[String]) -> Result<Vec<String>, AppError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let connection = self.connection.lock()?;
        let mut pending = Vec::new();

        for batch in ids.chunks(500) {
            let placeholders = (0..batch.len()).map(|_| "?").collect::<Vec<_>>().join(", ");
            let sql = format!(
                "SELECT message_id FROM notified_messages WHERE message_id IN ({placeholders})"
            );
            let mut statement = connection.prepare(&sql)?;
            let known: HashSet<String> = statement
                .query_map(rusqlite::params_from_iter(batch.iter()), |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            pending.extend(
                batch
                    .iter()
                    .filter(|id| !known.contains(id.as_str()))
                    .cloned(),
            );
        }

        Ok(pending)
    }

    /// Records that a toast was (or would have been) shown for these ids.
    ///
    /// This always runs, even while notifications are off or during a folder's
    /// first sync: announcing mail later that arrived while the setting was off
    /// would be a burst nobody asked for.
    pub fn mark_notified(&self, account_id: &str, ids: &[String]) -> Result<(), AppError> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;
        let now = Local::now().to_rfc3339();
        {
            let mut statement = transaction.prepare(
                "INSERT OR IGNORE INTO notified_messages (message_id, account_id, notified_at)
                 VALUES (?1, ?2, ?3)",
            )?;
            for id in ids {
                statement.execute(params![id, account_id, now])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Drops announcement records older than `days`, so the table stays small.
    pub fn prune_notified(&self, days: i64) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "DELETE FROM notified_messages
             WHERE julianday(notified_at) < julianday('now', ?1)",
            params![format!("-{days} days")],
        )?;
        Ok(())
    }

    /// Reads one cached message and its attachments for the archive writer.
    ///
    /// A message that is no longer cached is an error the caller reports: the
    /// archive's job is to copy what exists, never to invent a row.
    pub fn archive_snapshot(&self, message_id: &str) -> Result<ArchiveSnapshot, AppError> {
        let connection = self.connection.lock()?;

        let snapshot = connection
            .query_row(
                "SELECT account_id, folder, sender_name, sender_addr, recipients, subject,
                        preview, received_at, is_read, is_starred, is_important, label_ids,
                        body, body_html, links, unsubscribe
                 FROM messages WHERE id = ?1",
                [message_id],
                |row| {
                    Ok(ArchiveSnapshot {
                        account_id: row.get(0)?,
                        provider_id: String::new(),
                        folder: row.get(1)?,
                        sender_name: row.get(2)?,
                        sender_addr: row.get(3)?,
                        recipients: row.get(4)?,
                        subject: row.get(5)?,
                        preview: row.get(6)?,
                        received_at: row.get(7)?,
                        is_read: row.get(8)?,
                        is_starred: row.get(9)?,
                        is_important: row.get(10)?,
                        label_ids: row.get(11)?,
                        body_text: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
                        body_html: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
                        links: row.get(14)?,
                        unsubscribe: row.get::<_, Option<String>>(15)?.unwrap_or_default(),
                        attachments: Vec::new(),
                    })
                },
            )
            .optional()?;

        let mut snapshot = snapshot.ok_or_else(|| {
            AppError::InvalidData("That message is no longer stored. Refresh the inbox.".into())
        })?;

        snapshot.provider_id = message_id
            .split_once(':')
            .map(|(_, provider)| provider.to_string())
            .unwrap_or_default();

        let mut statement = connection.prepare(
            "SELECT id, provider_id, filename, mime_type, size_bytes
             FROM attachments WHERE message_id = ?1 ORDER BY rowid",
        )?;
        let rows = statement.query_map([message_id], |row| {
            Ok(ArchiveAttachmentMeta {
                attachment_id: row.get(0)?,
                provider_id: row.get(1)?,
                filename: row.get(2)?,
                mime_type: row.get(3)?,
                size_bytes: row.get(4)?,
            })
        })?;

        for row in rows {
            snapshot.attachments.push(row?);
        }

        Ok(snapshot)
    }

    /// Reads one message for export (text file), with its body and headers.
    pub fn export_message(
        &self,
        account_id: &str,
        message_id: &str,
    ) -> Result<ExportMessage, AppError> {
        let connection = self.connection.lock()?;
        let message = connection
            .query_row(
                "SELECT subject, sender_name, sender_addr, received_at, preview, body
                 FROM messages WHERE id = ?1 AND account_id = ?2",
                params![message_id, account_id],
                |row| {
                    Ok(ExportMessage {
                        subject: row.get(0)?,
                        sender: row.get(1)?,
                        address: row.get(2)?,
                        received_at: row.get(3)?,
                        preview: row.get(4)?,
                        body: row.get(5)?,
                    })
                },
            )
            .optional()?;

        message.ok_or_else(|| AppError::InvalidData("That message is no longer stored.".into()))
    }

    pub fn delete_account(&self, account_id: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "DELETE FROM draft_meta
             WHERE message_id IN (SELECT id FROM messages WHERE account_id = ?1)",
            params![account_id],
        )?;
        connection.execute("DELETE FROM accounts WHERE id = ?1", params![account_id])?;
        Ok(())
    }

    /// One real account in the shape the sync layer needs.
    pub fn stored_account(&self, account_id: &str) -> Result<Option<StoredAccount>, AppError> {
        let connection = self.connection.lock()?;
        let account = connection
            .query_row(
                "SELECT id, provider_kind, needs_reconnect
                 FROM accounts WHERE id = ?1 AND is_sample = 0",
                params![account_id],
                |row| {
                    Ok(StoredAccount {
                        id: row.get(0)?,
                        kind: row.get(1)?,
                        needs_reconnect: row.get::<_, i64>(2)? != 0,
                    })
                },
            )
            .optional()?;

        Ok(account)
    }

    /// The account id and provider id behind a stored message id.
    pub fn message_target(&self, message_id: &str) -> Result<Option<(String, String)>, AppError> {
        let connection = self.connection.lock()?;
        let stored: Option<String> = connection
            .query_row(
                "SELECT id FROM messages WHERE id = ?1",
                params![message_id],
                |row| row.get(0),
            )
            .optional()?;

        Ok(stored.and_then(|id| split_target(&id)))
    }

    /// Remembers which Gmail draft a cached message is, plus its recipients.
    pub fn save_draft_meta(
        &self,
        message_id: &str,
        draft_id: &str,
        to: &str,
        cc: &str,
        bcc: &str,
    ) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO draft_meta (message_id, draft_id, to_list, cc, bcc, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(message_id) DO UPDATE SET
               draft_id   = excluded.draft_id,
               to_list    = excluded.to_list,
               cc         = excluded.cc,
               bcc        = excluded.bcc,
               updated_at = excluded.updated_at",
            params![message_id, draft_id, to, cc, bcc, Utc::now().to_rfc3339()],
        )?;

        Ok(())
    }

    pub fn draft_meta(&self, message_id: &str) -> Result<Option<DraftMeta>, AppError> {
        let connection = self.connection.lock()?;
        let meta = connection
            .query_row(
                "SELECT draft_id, to_list, cc, bcc FROM draft_meta WHERE message_id = ?1",
                params![message_id],
                |row| {
                    Ok(DraftMeta {
                        draft_id: row.get(0)?,
                        to: row.get(1)?,
                        cc: row.get(2)?,
                        bcc: row.get(3)?,
                    })
                },
            )
            .optional()?;

        Ok(meta)
    }

    pub fn delete_draft_meta(&self, message_id: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "DELETE FROM draft_meta WHERE message_id = ?1",
            params![message_id],
        )?;

        Ok(())
    }

    /// Records a send attempt before the provider is called.
    ///
    /// The row starts as `pending`, so an interrupted send is visible as such
    /// instead of disappearing without a trace.
    pub fn begin_send(
        &self,
        account_id: &str,
        recipients: &str,
        cc: &str,
        bcc: &str,
        subject: &str,
    ) -> Result<String, AppError> {
        let id = format!(
            "send_{}_{}",
            Utc::now().timestamp_micros(),
            rand::random::<u32>()
        );
        let now = Utc::now().to_rfc3339();

        let connection = self.connection.lock()?;
        connection.execute(
            "INSERT INTO send_log
               (id, account_id, recipients, cc, bcc, subject, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?7)",
            params![id, account_id, recipients, cc, bcc, subject, now],
        )?;

        Ok(id)
    }

    /// Marks a send the provider accepted and stores its ids.
    pub fn finish_send(
        &self,
        id: &str,
        account_id: &str,
        provider_id: Option<&str>,
        thread_id: Option<&str>,
        rfc_message_id: &str,
    ) -> Result<(), AppError> {
        let message_id = provider_id
            .filter(|value| !value.is_empty())
            .map(|value| format!("{account_id}:{value}"))
            .unwrap_or_default();
        let now = Utc::now().to_rfc3339();

        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE send_log
             SET status = 'accepted',
                 provider_id = ?2,
                 message_id = ?3,
                 thread_id = ?4,
                 rfc_message_id = ?5,
                 error = '',
                 updated_at = ?6
             WHERE id = ?1",
            params![
                id,
                provider_id.unwrap_or_default(),
                message_id,
                thread_id.unwrap_or_default(),
                rfc_message_id,
                now,
            ],
        )?;

        Ok(())
    }

    /// Marks a send the provider never accepted.
    pub fn fail_send(&self, id: &str, error: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE send_log SET status = 'failed', error = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, error, Utc::now().to_rfc3339()],
        )?;

        Ok(())
    }

    /// One send report by its local id.
    pub fn send_report(&self, id: &str) -> Result<Option<SendReport>, AppError> {
        let connection = self.connection.lock()?;
        let report = connection
            .query_row(
                "SELECT id, account_id, message_id, provider_id, thread_id, recipients,
                        cc, bcc, subject, status, error, bounce_status, bounce_detail,
                        bounce_recipients, bounce_message_id, created_at, updated_at
                 FROM send_log WHERE id = ?1",
                params![id],
                send_report_row,
            )
            .optional()?;

        Ok(report)
    }

    /// Every send report for the selection, newest first.
    pub fn list_send_reports(&self, account_id: Option<&str>) -> Result<Vec<SendReport>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, account_id, message_id, provider_id, thread_id, recipients,
                    cc, bcc, subject, status, error, bounce_status, bounce_detail,
                    bounce_recipients, bounce_message_id, created_at, updated_at
             FROM send_log
             WHERE (?1 IS NULL OR account_id = ?1)
             ORDER BY created_at DESC",
        )?;

        let rows = statement.query_map([account_id], send_report_row)?;
        let mut reports = Vec::new();
        for report in rows {
            reports.push(report?);
        }

        Ok(reports)
    }

    /// Applies one action to the cached row.
    ///
    /// Called only after Gmail accepted the same change, so the cache never
    /// disagrees with the mailbox. Returns false when the row is already gone.
    pub fn apply_action(&self, message_id: &str, action: &str) -> Result<bool, AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;

        let row: Option<(String, i64, i64, i64, String, String)> = transaction
            .query_row(
                "SELECT account_id, is_read, is_starred, is_important, folder, label_ids
                 FROM messages WHERE id = ?1",
                params![message_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .optional()?;

        let Some((account_id, is_read, is_starred, is_important, folder, label_ids)) = row else {
            return Ok(false);
        };

        let mut ids = split_labels(&label_ids);
        let mut read = is_read != 0;
        let mut starred = is_starred != 0;
        let mut important = is_important != 0;
        let mut next_folder = folder;

        match action {
            "read" => {
                read = true;
                remove_label(&mut ids, "UNREAD");
            }
            "unread" => {
                read = false;
                add_label(&mut ids, "UNREAD");
            }
            "star" => {
                starred = true;
                add_label(&mut ids, "STARRED");
            }
            "unstar" => {
                starred = false;
                remove_label(&mut ids, "STARRED");
            }
            "important" => {
                important = true;
                add_label(&mut ids, "IMPORTANT");
            }
            "unimportant" => {
                important = false;
                remove_label(&mut ids, "IMPORTANT");
            }
            "archive" => {
                remove_label(&mut ids, "INBOX");
                if next_folder == "inbox" {
                    next_folder = "archive".into();
                }
            }
            "trash" => {
                remove_label(&mut ids, "INBOX");
                remove_label(&mut ids, "SPAM");
                add_label(&mut ids, "TRASH");
                next_folder = "trash".into();
            }
            "spam" => {
                remove_label(&mut ids, "INBOX");
                add_label(&mut ids, "SPAM");
                next_folder = "spam".into();
            }
            other => {
                return Err(AppError::InvalidData(format!(
                    "unknown message action: {other}"
                )))
            }
        }

        transaction.execute(
            "UPDATE messages
             SET is_read = ?2, is_starred = ?3, is_important = ?4, folder = ?5, label_ids = ?6
             WHERE id = ?1",
            params![
                message_id,
                if read { 1_i64 } else { 0 },
                if starred { 1_i64 } else { 0 },
                if important { 1_i64 } else { 0 },
                next_folder,
                ids.join(","),
            ],
        )?;

        refresh_unread(&transaction, &account_id)?;
        transaction.commit()?;

        Ok(true)
    }

    /// Adds one rule and recomputes the flag for the account's cached mail.
    ///
    /// The rule is written first and the message flags second, in the same
    /// transaction: the rule is the source of truth, and a failed provider move
    /// must never lose it.
    pub fn add_blocked_sender(
        &self,
        account_id: &str,
        kind: &str,
        pattern: &str,
        now: &str,
    ) -> Result<String, AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;
        let id = format!("{account_id}:{kind}:{pattern}");
        transaction.execute(
            "INSERT OR IGNORE INTO blocked_senders (id, account_id, kind, pattern, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, account_id, kind, pattern, now],
        )?;
        apply_blocks_tx(&transaction, account_id)?;
        transaction.commit()?;

        Ok(id)
    }

    /// Removes one rule. Mail already in Spam stays there on purpose.
    pub fn remove_blocked_sender(&self, id: &str) -> Result<bool, AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;
        let account_id: Option<String> = transaction
            .query_row(
                "SELECT account_id FROM blocked_senders WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;

        let Some(account_id) = account_id else {
            return Ok(false);
        };

        transaction.execute("DELETE FROM blocked_senders WHERE id = ?1", params![id])?;
        apply_blocks_tx(&transaction, &account_id)?;
        transaction.commit()?;

        Ok(true)
    }

    /// Every rule of one account, or of every account when `account_id` is
    /// `None` or `"all"`.
    pub fn list_blocked_senders(
        &self,
        account_id: Option<&str>,
    ) -> Result<Vec<BlockedSender>, AppError> {
        let account_id = account_id.filter(|value| *value != "all");
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, account_id, kind, pattern, created_at
             FROM blocked_senders
             WHERE (?1 IS NULL OR account_id = ?1)
             ORDER BY created_at DESC, id ASC",
        )?;

        let rows = statement.query_map([account_id], |row| {
            Ok(BlockedSender {
                id: row.get(0)?,
                account_id: row.get(1)?,
                kind: row.get(2)?,
                pattern: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;

        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// How many cached messages the account's rules currently hide.
    pub fn blocked_total(&self, account_id: &str) -> Result<usize, AppError> {
        let connection = self.connection.lock()?;
        let count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM messages WHERE account_id = ?1 AND blocked = 1",
            params![account_id],
            |row| row.get(0),
        )?;

        Ok(count.max(0) as usize)
    }

    /// Blocked mail that is still sitting in the Inbox on the provider.
    ///
    /// Returns `(message_id, provider_id)` pairs, oldest first, so a sweep can
    /// empty the Inbox in a stable order without another lookup.
    pub fn blocked_inbox_targets(
        &self,
        account_id: &str,
    ) -> Result<Vec<(String, String)>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT id FROM messages
             WHERE account_id = ?1 AND blocked = 1 AND folder = 'inbox'
             ORDER BY received_at ASC, id ASC",
        )?;
        let rows = statement.query_map(params![account_id], |row| row.get::<_, String>(0))?;

        let mut targets = Vec::new();
        for row in rows {
            let message_id = row?;
            if let Some((_, provider_id)) = split_target(&message_id) {
                targets.push((message_id, provider_id));
            }
        }

        Ok(targets)
    }

    /// Which of these message ids the account's rules currently hide.
    ///
    /// Call this after the page is stored: the flag is written by the same
    /// transaction as the message, so it is the one answer both the list and the
    /// notification path use.
    pub fn blocked_among(
        &self,
        account_id: &str,
        message_ids: &[String],
    ) -> Result<HashSet<String>, AppError> {
        if message_ids.is_empty() {
            return Ok(HashSet::new());
        }

        let connection = self.connection.lock()?;
        let marks = vec!["?"; message_ids.len()].join(",");
        let sql = format!(
            "SELECT id FROM messages
             WHERE account_id = ?1 AND blocked = 1 AND id IN ({marks})"
        );
        let mut statement = connection.prepare(&sql)?;
        let mut values: Vec<&dyn rusqlite::ToSql> = vec![&account_id];
        values.extend(message_ids.iter().map(|id| id as &dyn rusqlite::ToSql));
        let rows = statement.query_map(values.as_slice(), |row| row.get::<_, String>(0))?;

        Ok(rows.collect::<Result<HashSet<_>, _>>()?)
    }

    /// The folder a cached message currently sits in.
    pub fn message_folder(&self, message_id: &str) -> Result<Option<String>, AppError> {
        let connection = self.connection.lock()?;
        Ok(connection
            .query_row(
                "SELECT folder FROM messages WHERE id = ?1",
                params![message_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Removes one cached row after the provider deleted the message for good.
    ///
    /// Attachments cascade with the row, so nothing is left pointing at a
    /// message that no longer exists.
    pub fn remove_message(&self, message_id: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute("DELETE FROM messages WHERE id = ?1", params![message_id])?;
        Ok(())
    }

    /// Drops one folder from the cache and forgets its paging cursor.
    ///
    /// Used after a permanent delete: the provider is the truth, so the next
    /// sync must fetch the folder from its first page instead of trusting rows
    /// that were just removed.
    pub fn clear_folder(&self, account_id: &str, folder: &str) -> Result<(), AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;

        transaction.execute(
            "DELETE FROM messages WHERE account_id = ?1 AND folder = ?2",
            params![account_id, folder],
        )?;
        transaction.execute(
            "DELETE FROM folder_state WHERE account_id = ?1 AND folder = ?2",
            params![account_id, folder],
        )?;

        transaction.commit()?;
        Ok(())
    }

    /// The provider label ids currently cached for one message.
    pub fn message_labels(&self, message_id: &str) -> Result<Option<Vec<String>>, AppError> {
        let connection = self.connection.lock()?;
        let stored: Option<String> = connection
            .query_row(
                "SELECT label_ids FROM messages WHERE id = ?1",
                params![message_id],
                |row| row.get(0),
            )
            .optional()?;

        Ok(stored.map(|value| split_labels(&value)))
    }

    /// Replaces one message's label list after a successful Gmail change.
    pub fn set_message_labels(&self, message_id: &str, labels: &[String]) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE messages SET label_ids = ?2 WHERE id = ?1",
            params![message_id, labels.join(",")],
        )?;
        Ok(())
    }

    /// User labels for the sidebar, with the number of cached messages each one
    /// carries. Ordered by name so the list does not jump between refreshes.
    pub fn list_labels(&self, account_id: Option<&str>) -> Result<Vec<Label>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT l.id, l.account_id, l.provider_id, l.name, l.color,
                    (SELECT COUNT(*) FROM messages m
                      WHERE m.account_id = l.account_id
                        AND m.folder <> 'trash'
                        AND instr(',' || m.label_ids || ',',
                                  ',' || l.provider_id || ',') > 0)
             FROM labels l
             WHERE (?1 IS NULL OR l.account_id = ?1)
             ORDER BY l.name COLLATE NOCASE",
        )?;

        let rows = statement.query_map([account_id], |row| {
            Ok(Label {
                id: row.get(0)?,
                account_id: row.get(1)?,
                provider_id: row.get(2)?,
                name: row.get(3)?,
                color: row.get(4)?,
                count: row.get(5)?,
            })
        })?;

        let mut labels = Vec::new();
        for label in rows {
            labels.push(label?);
        }
        Ok(labels)
    }

    /// Stores the labels Gmail just reported, dropping ones it no longer has.
    pub fn replace_labels(&self, account_id: &str, labels: &[RemoteLabel]) -> Result<(), AppError> {
        let mut connection = self.connection.lock()?;
        let transaction = connection.transaction()?;

        transaction.execute(
            "DELETE FROM labels WHERE account_id = ?1",
            params![account_id],
        )?;

        for label in labels {
            insert_label(&transaction, account_id, label)?;
        }

        transaction.commit()?;
        Ok(())
    }

    /// Inserts or updates one label and returns it in the sidebar shape.
    pub fn upsert_label(&self, account_id: &str, label: &RemoteLabel) -> Result<Label, AppError> {
        let id = format!("{account_id}:{}", label.id);

        {
            let connection = self.connection.lock()?;
            insert_label(&connection, account_id, label)?;
        }

        self.label(&id)?
            .ok_or_else(|| AppError::InvalidData("label after save".into()))
    }

    /// One label with its cached message count.
    pub fn label(&self, id: &str) -> Result<Option<Label>, AppError> {
        let connection = self.connection.lock()?;
        let label = connection
            .query_row(
                "SELECT l.id, l.account_id, l.provider_id, l.name, l.color,
                        (SELECT COUNT(*) FROM messages m
                          WHERE m.account_id = l.account_id
                            AND instr(',' || m.label_ids || ',',
                                      ',' || l.provider_id || ',') > 0)
                 FROM labels l WHERE l.id = ?1",
                params![id],
                |row| {
                    Ok(Label {
                        id: row.get(0)?,
                        account_id: row.get(1)?,
                        provider_id: row.get(2)?,
                        name: row.get(3)?,
                        color: row.get(4)?,
                        count: row.get(5)?,
                    })
                },
            )
            .optional()?;

        Ok(label)
    }

    /// Renames a cached label. Gmail is updated first by the caller.
    pub fn rename_label(&self, id: &str, name: &str) -> Result<(), AppError> {
        let connection = self.connection.lock()?;
        connection.execute(
            "UPDATE labels SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    /// Lists message summaries, newest first, optionally filtered to one account.
    pub fn list_messages(&self, account_id: Option<&str>) -> Result<Vec<Mail>, AppError> {
        let connection = self.connection.lock()?;
        let mut statement = connection.prepare(
            "SELECT id,
                    account_id,
                    sender_name,
                    sender_addr,
                    recipients,
                    sender_initials,
                    avatar,
                    tone,
                    subject,
                    preview,
                    received_at,
                    is_read,
                    is_starred,
                    is_important,
                    blocked,
                    has_attachments,
                    label,
                    folder,
                    body,
                    body_html,
                    label_ids,
                    links,
                    unsubscribe
             FROM messages
             WHERE (?1 IS NULL OR account_id = ?1)
             ORDER BY received_at DESC, id ASC",
        )?;

        let rows = statement.query_map([account_id], |row| {
            Ok(MessageRow {
                id: row.get(0)?,
                account_id: row.get(1)?,
                sender_name: row.get(2)?,
                sender_addr: row.get(3)?,
                recipients: row.get(4)?,
                sender_initials: row.get(5)?,
                avatar: row.get(6)?,
                tone: row.get(7)?,
                subject: row.get(8)?,
                preview: row.get(9)?,
                received_at: row.get(10)?,
                is_read: row.get(11)?,
                is_starred: row.get(12)?,
                is_important: row.get(13)?,
                blocked: row.get::<_, i64>(14)? != 0,
                has_attachments: row.get(15)?,
                label: row.get(16)?,
                folder: row.get(17)?,
                body: row.get(18)?,
                body_html: row.get(19)?,
                label_ids: row.get(20)?,
                links: row.get(21)?,
                unsubscribe: row.get(22)?,
            })
        })?;

        let mut messages = Vec::new();
        for row in rows {
            let row = row?;
            messages.push(Mail {
                id: row.id,
                account_id: row.account_id,
                sender: row.sender_name,
                address: row.sender_addr,
                recipients: row.recipients,
                initials: row.sender_initials,
                avatar: row.avatar,
                tone: row.tone,
                subject: row.subject,
                preview: row.preview,
                time: time_format::label(&row.received_at),
                unread: !row.is_read,
                starred: row.is_starred,
                important: row.is_important,
                blocked: row.blocked,
                attachment: row.has_attachments,
                attachments: Vec::new(),
                label: row.label,
                label_ids: split_labels(&row.label_ids),
                folder: row.folder,
                body: row.body,
                body_html: row.body_html.filter(|html| !html.trim().is_empty()),
                links: parse_links(&row.links),
                unsubscribe: row
                    .unsubscribe
                    .and_then(|value| serde_json::from_str::<Unsubscribe>(&value).ok()),
            });
        }

        let attachments = attachment_map(&connection, account_id)?;
        for message in &mut messages {
            if let Some(found) = attachments.get(&message.id) {
                message.attachments = found.clone();
            }
        }

        Ok(messages)
    }

    /// One stored attachment, so the native layer can name the saved file and
    /// refuse an id that does not belong to the message.
    pub fn attachment(
        &self,
        message_id: &str,
        provider_id: &str,
    ) -> Result<Option<StoredAttachment>, AppError> {
        let connection = self.connection.lock()?;
        let attachment = connection
            .query_row(
                "SELECT filename FROM attachments
                 WHERE message_id = ?1 AND provider_id = ?2
                 LIMIT 1",
                params![message_id, provider_id],
                |row| {
                    Ok(StoredAttachment {
                        filename: row.get(0)?,
                    })
                },
            )
            .optional()?;

        Ok(attachment)
    }

    /// How one cached message asks to be unsubscribed from, if it does.
    ///
    /// The value was extracted from the provider's headers or HTML when the
    /// message was stored, so no request is made to answer the button.
    pub fn unsubscribe(&self, message_id: &str) -> Result<Option<Unsubscribe>, AppError> {
        let connection = self.connection.lock()?;
        let stored: Option<String> = connection
            .query_row(
                "SELECT unsubscribe FROM messages WHERE id = ?1",
                [message_id],
                |row| row.get(0),
            )
            .optional()?;

        Ok(stored.and_then(|value| serde_json::from_str(&value).ok()))
    }
}

/// Reads the stored JSON list of a message's buttons.
fn parse_links(value: &str) -> Vec<MailLink> {
    serde_json::from_str(value).unwrap_or_default()
}

/// Maps one `send_log` row to the shape the frontend reads.
fn send_report_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SendReport> {
    Ok(SendReport {
        id: row.get(0)?,
        account_id: row.get(1)?,
        message_id: row.get(2)?,
        provider_id: row.get(3)?,
        thread_id: row.get(4)?,
        recipients: row.get(5)?,
        cc: row.get(6)?,
        bcc: row.get(7)?,
        subject: row.get(8)?,
        status: row.get(9)?,
        error: row.get(10)?,
        bounce_status: row.get(11)?,
        bounce_detail: row.get(12)?,
        bounce_recipients: row.get(13)?,
        bounce_message_id: row.get(14)?,
        created_at: row.get(15)?,
        updated_at: row.get(16)?,
    })
}

/// Attaches a freshly synced bounce report to the send it belongs to.
///
/// The match is by `Message-ID` first, because that is exact. When the provider
/// did not carry the reference, the failed address plus a recent send is the
/// fallback: a bounce can only belong to a message sent to that address.
fn record_bounces(
    transaction: &rusqlite::Transaction<'_>,
    account_id: &str,
    messages: &[FetchedMessage],
) -> Result<(), AppError> {
    for message in messages {
        let Some(bounce) = &message.bounce else {
            continue;
        };

        let Some(send_id) = match_bounce(transaction, account_id, message, bounce)? else {
            continue;
        };

        transaction.execute(
            "UPDATE send_log
             SET status = 'bounced',
                 bounce_status = ?2,
                 bounce_detail = ?3,
                 bounce_recipients = ?4,
                 bounce_message_id = ?5,
                 updated_at = ?6
             WHERE id = ?1",
            params![
                send_id,
                bounce.status,
                bounce.detail,
                bounce.recipients,
                format!("{account_id}:{}", message.provider_id),
                Utc::now().to_rfc3339(),
            ],
        )?;
    }

    Ok(())
}

fn match_bounce(
    transaction: &rusqlite::Transaction<'_>,
    account_id: &str,
    message: &FetchedMessage,
    bounce: &providers::BounceInfo,
) -> Result<Option<String>, AppError> {
    let referenced: Vec<String> = [message.in_reply_to.as_str(), message.references.as_str()]
        .iter()
        .flat_map(|value| message_ids(value))
        .collect();

    let candidates: Vec<(String, String, String, String)> = {
        let mut statement = transaction.prepare(
            "SELECT id, rfc_message_id, recipients, created_at
             FROM send_log
             WHERE account_id = ?1 AND status IN ('accepted','pending')
             ORDER BY created_at DESC
             LIMIT 200",
        )?;
        let rows = statement.query_map(params![account_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    for (id, rfc_message_id, _, _) in &candidates {
        let stored = normalize_message_id(rfc_message_id);
        if !stored.is_empty() && referenced.iter().any(|reference| reference == &stored) {
            return Ok(Some(id.clone()));
        }
    }

    let cutoff = Utc::now() - Duration::days(14);
    let failed: Vec<String> = bounce
        .recipients
        .split(',')
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .map(|address| address.to_ascii_lowercase())
        .collect();

    for (id, _, recipients, created_at) in &candidates {
        let recent = DateTime::parse_from_rfc3339(created_at)
            .map(|moment| moment.with_timezone(&Utc) >= cutoff)
            .unwrap_or(true);
        if !recent {
            continue;
        }

        let haystack = recipients.to_ascii_lowercase();
        if failed.iter().any(|address| haystack.contains(address)) {
            return Ok(Some(id.clone()));
        }
    }

    Ok(None)
}

/// The ids inside `<...>` in a `References` or `In-Reply-To` header.
fn message_ids(value: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = value;

    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('>') else {
            break;
        };
        let id = normalize_message_id(&after[..end]);
        if !id.is_empty() {
            ids.push(id);
        }
        rest = &after[end + 1..];
    }

    ids
}

fn normalize_message_id(value: &str) -> String {
    value
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
        .to_ascii_lowercase()
}

/// Splits an `account:provider` id (used by messages and labels).
fn split_target(value: &str) -> Option<(String, String)> {
    value
        .split_once(':')
        .map(|(account, provider)| (account.to_string(), provider.to_string()))
}

/// Turns the stored comma-separated label ids back into a list.
fn split_labels(value: &str) -> Vec<String> {
    value
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

fn add_label(labels: &mut Vec<String>, label: &str) {
    if !labels.iter().any(|existing| existing == label) {
        labels.push(label.to_string());
    }
}

fn remove_label(labels: &mut Vec<String>, label: &str) {
    labels.retain(|existing| existing != label);
}

fn insert_label(
    connection: &Connection,
    account_id: &str,
    label: &RemoteLabel,
) -> Result<(), AppError> {
    connection.execute(
        "INSERT OR REPLACE INTO labels (id, account_id, provider_id, name, color, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            format!("{account_id}:{}", label.id),
            account_id,
            label.id,
            label.name,
            label.background(),
            Local::now().to_rfc3339(),
        ],
    )?;

    Ok(())
}

/// The one definition of "this sender is blocked".
///
/// Every query uses it, so the rule can never mean two things. `instr()` finds
/// the first `@`, matching `blocked::domain_of`, and the `instr(...) > 0` guard
/// keeps an address with no `@` from matching a domain by accident. Patterns are
/// stored lowercase by `add_blocked_sender`.
const BLOCKED_MATCH: &str = "EXISTS (
    SELECT 1 FROM blocked_senders b
     WHERE b.account_id = messages.account_id
       AND ((b.kind = 'address' AND lower(messages.sender_addr) = b.pattern)
         OR (b.kind = 'domain'
             AND instr(messages.sender_addr, '@') > 0
             AND lower(substr(messages.sender_addr, instr(messages.sender_addr, '@') + 1)) = b.pattern)))";

/// Recomputes `blocked` for one account, touching only the rows that change.
///
/// Runs inside the writer's transaction, after the page is stored: `INSERT OR
/// REPLACE` resets every column it does not name, so this must follow it.
/// Sent and drafts are never blocked.
fn apply_blocks_tx(
    transaction: &rusqlite::Transaction<'_>,
    account_id: &str,
) -> Result<(), AppError> {
    transaction.execute(
        &format!(
            "UPDATE messages
                SET blocked = CASE WHEN {m} THEN 1 ELSE 0 END
              WHERE account_id = ?1
                AND folder NOT IN ('sent', 'drafts')
                AND blocked <> CASE WHEN {m} THEN 1 ELSE 0 END",
            m = BLOCKED_MATCH
        ),
        params![account_id],
    )?;

    Ok(())
}

/// Recomputes the inbox unread badge after a message changed state.
fn refresh_unread(
    transaction: &rusqlite::Transaction<'_>,
    account_id: &str,
) -> Result<(), AppError> {
    let unread: i64 = transaction.query_row(
        "SELECT COUNT(*) FROM messages
         WHERE account_id = ?1 AND folder = 'inbox' AND is_read = 0 AND blocked = 0",
        params![account_id],
        |row| row.get(0),
    )?;

    transaction.execute(
        "UPDATE mailboxes SET unread = ?2 WHERE account_id = ?1 AND kind = 'inbox'",
        params![account_id, unread],
    )?;

    Ok(())
}

/// Writes or updates the given messages, each in the folder its labels name.
fn store_folder_messages(
    transaction: &rusqlite::Transaction<'_>,
    account_id: &str,
    messages: &[FetchedMessage],
) -> Result<(), AppError> {
    for message in messages {
        let message_id = format!("{account_id}:{}", message.provider_id);
        let links = serde_json::to_string(&message.links).unwrap_or_else(|_| "[]".into());
        let unsubscribe = message
            .unsubscribe
            .as_ref()
            .and_then(|value| serde_json::to_string(value).ok());
        // Defense in depth: every adapter sanitizes, and the cache refuses to
        // store anything that is not sanitized even if a future adapter forgets.
        let body_html = providers::text::sanitize_html(&message.body_html);

        transaction.execute(
            "INSERT OR REPLACE INTO messages
               (id, account_id, mailbox_kind, sender_name, sender_addr, sender_initials,
                avatar, tone, subject, preview, received_at, is_read, is_starred,
                is_important, has_attachments, label, folder, body, body_html,
                label_ids, links, unsubscribe, recipients)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL, ?3, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                message_id,
                account_id,
                message.folder,
                message.sender,
                message.address,
                message.initials,
                message.tone,
                message.subject,
                message.preview,
                message.received_at,
                !message.unread,
                message.starred,
                message.important,
                message.has_attachments,
                if message.body.trim().is_empty() {
                    None
                } else {
                    Some(&message.body)
                },
                // Store the empty string for text-only mail, so `body_html IS
                // NULL` keeps meaning "a row cached before this column existed".
                body_html,
                message.label_ids.join(","),
                links,
                unsubscribe,
                message.recipients,
            ],
        )?;
        store_attachments(transaction, &message_id, message)?;
    }

    // INSERT OR REPLACE reset `blocked` on every row above, so the flags are
    // recomputed here, inside the same transaction, for any writer.
    apply_blocks_tx(transaction, account_id)?;

    Ok(())
}

/// Replaces one message's attachment metadata.
///
/// The bytes are deliberately not cached; only what the reading pane needs to
/// list the files and the provider id a download request must carry.
fn store_attachments(
    transaction: &rusqlite::Transaction<'_>,
    message_id: &str,
    message: &FetchedMessage,
) -> Result<(), AppError> {
    transaction.execute(
        "DELETE FROM attachments WHERE message_id = ?1",
        params![message_id],
    )?;

    for (index, attachment) in message.attachments.iter().enumerate() {
        transaction.execute(
            "INSERT OR REPLACE INTO attachments
               (id, message_id, provider_id, filename, mime_type, size_bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                format!("{message_id}:{index}"),
                message_id,
                attachment.provider_id,
                attachment.filename,
                attachment.mime_type,
                attachment.size.min(i64::MAX as u64) as i64,
            ],
        )?;
    }

    Ok(())
}

/// Every attachment for the visible messages, grouped by message id.
fn attachment_map(
    connection: &Connection,
    account_id: Option<&str>,
) -> Result<HashMap<String, Vec<AttachmentMeta>>, AppError> {
    let mut statement = connection.prepare(
        "SELECT a.message_id, a.provider_id, a.filename, a.mime_type, a.size_bytes
         FROM attachments a
         JOIN messages m ON m.id = a.message_id
         WHERE (?1 IS NULL OR m.account_id = ?1)
         ORDER BY a.rowid",
    )?;

    let rows = statement.query_map([account_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            AttachmentMeta {
                id: row.get(1)?,
                name: row.get(2)?,
                mime_type: row.get(3)?,
                size: row.get::<_, i64>(4)?.max(0) as u64,
            },
        ))
    })?;

    let mut attachments: HashMap<String, Vec<AttachmentMeta>> = HashMap::new();
    for row in rows {
        let (message_id, attachment) = row?;
        attachments.entry(message_id).or_default().push(attachment);
    }

    Ok(attachments)
}

/// Recomputes the unread badge and stores where the next page begins.
fn finish_folder(
    transaction: &rusqlite::Transaction<'_>,
    account_id: &str,
    folder: &str,
    next_page_token: Option<&str>,
) -> Result<(), AppError> {
    if folder == "inbox" {
        let unread: i64 = transaction.query_row(
            "SELECT COUNT(*) FROM messages
             WHERE account_id = ?1 AND folder = 'inbox' AND is_read = 0 AND blocked = 0",
            params![account_id],
            |row| row.get(0),
        )?;

        transaction.execute(
            "UPDATE mailboxes SET unread = ?2 WHERE account_id = ?1 AND kind = 'inbox'",
            params![account_id, unread],
        )?;
    }

    transaction.execute(
        "INSERT INTO folder_state (account_id, folder, cursor, last_sync_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account_id, folder) DO UPDATE SET
           cursor = excluded.cursor,
           last_sync_at = excluded.last_sync_at,
           last_error = NULL",
        params![
            account_id,
            folder,
            next_page_token,
            Local::now().to_rfc3339()
        ],
    )?;

    Ok(())
}

/// Converts rows cached before `body_html` existed.
///
/// Some senders put a whole HTML document in their `text/plain` part. Those
/// rows were stored verbatim and shown as markup. The repair turns them into
/// readable text plus sanitized HTML, and re-runs link extraction so their
/// buttons appear without waiting for another sync.
fn repair_legacy_bodies(connection: &mut Connection) -> Result<(), AppError> {
    struct LegacyBody {
        id: String,
        body: Option<String>,
    }

    let rows: Vec<LegacyBody> = {
        let mut statement =
            connection.prepare("SELECT id, body FROM messages WHERE body_html IS NULL")?;
        let rows = statement.query_map([], |row| {
            Ok(LegacyBody {
                id: row.get(0)?,
                body: row.get(1)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    if rows.is_empty() {
        return Ok(());
    }

    let transaction = connection.transaction()?;

    for row in rows {
        let LegacyBody { id, body } = row;

        match body {
            Some(body) if providers::text::looks_like_html(&body) => {
                let text = providers::text::html_to_text(&body);
                let html = providers::text::sanitize_html(&body);
                let found = providers::text::html_links(&body);
                let links = serde_json::to_string(&found.links).unwrap_or_else(|_| "[]".into());
                let unsubscribe = found
                    .unsubscribe
                    .as_ref()
                    .and_then(|value| serde_json::to_string(value).ok());

                transaction.execute(
                    "UPDATE messages
                     SET body = ?2, body_html = ?3, links = ?4, unsubscribe = ?5
                     WHERE id = ?1",
                    params![id, text, html, links, unsubscribe],
                )?;
            }
            _ => {
                // Mark plain or empty bodies as processed; the reading pane
                // falls back to the text column when this stays empty.
                transaction.execute(
                    "UPDATE messages SET body_html = '' WHERE id = ?1",
                    params![id],
                )?;
            }
        }
    }

    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_memory() -> Database {
        Database::prepare(Connection::open_in_memory().expect("open in-memory database"))
            .expect("prepare database")
    }

    fn fetched(id: &str, unread: bool) -> FetchedMessage {
        FetchedMessage {
            provider_id: id.to_string(),
            rfc_message_id: String::new(),
            sender: "Sara Ali".into(),
            address: "sara@example.com".into(),
            recipients: "william@gmail.com".into(),
            in_reply_to: String::new(),
            references: String::new(),
            bounce: None,
            initials: "SA".into(),
            tone: "rose".into(),
            subject: "Hello".into(),
            preview: "A short preview".into(),
            received_at: Local::now().to_rfc3339(),
            unread,
            starred: false,
            important: false,
            has_attachments: false,
            body: "Hello there".into(),
            body_html: String::new(),
            links: Vec::new(),
            unsubscribe: None,
            attachments: Vec::new(),
            folder: "inbox".into(),
            label_ids: vec!["INBOX".into()],
        }
    }

    #[test]
    fn seeds_two_accounts_with_distinct_ids() {
        let database = in_memory();
        let accounts = database.list_accounts().expect("list accounts");

        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].email, "william@gmail.com");
        assert_eq!(accounts[1].email, "william@outlook.com");

        let ids: std::collections::HashSet<_> = accounts.iter().map(|a| &a.id).collect();
        assert_eq!(ids.len(), accounts.len());
        assert!(accounts.iter().all(|account| !account.needs_reconnect));
    }

    #[test]
    fn unread_totals_come_from_mailboxes() {
        let database = in_memory();
        let accounts = database.list_accounts().expect("list accounts");
        let unread: Vec<i64> = accounts.iter().map(|a| a.unread).collect();

        assert_eq!(unread, vec![12, 8]);
    }

    #[test]
    fn filters_messages_by_account() {
        let database = in_memory();

        assert_eq!(database.list_messages(None).expect("all").len(), 8);
        assert_eq!(
            database
                .list_messages(Some("acc_gmail"))
                .expect("gmail")
                .len(),
            5
        );
        assert_eq!(
            database
                .list_messages(Some("acc_outlook"))
                .expect("outlook")
                .len(),
            3
        );
    }

    #[test]
    fn keeps_messages_newest_first() {
        let database = in_memory();
        let messages = database.list_messages(None).expect("list messages");

        let ids: Vec<&str> = messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2", "3", "4", "6", "7", "8", "9"]);
    }

    #[test]
    fn real_account_replaces_samples_and_caches_messages() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_1", "google", "me@gmail.com", "Me")
            .expect("upsert account");

        assert_eq!(database.list_accounts().expect("accounts").len(), 1);
        assert_eq!(account.email, "me@gmail.com");

        database
            .replace_folder(
                &account.id,
                "inbox",
                &[fetched("a", true), fetched("b", false)],
                None,
            )
            .expect("replace inbox");

        let messages = database.list_messages(None).expect("messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].folder, "inbox");
        assert!(messages[0].body.is_some());

        let accounts = database.list_accounts().expect("accounts");
        assert_eq!(accounts[0].unread, 1);
    }

    #[test]
    fn keeps_a_messages_links_and_unsubscribe_round_trip() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_2", "google", "news@gmail.com", "News")
            .expect("upsert account");

        let mut message = fetched("news", false);
        message.links = vec![MailLink {
            label: "View in browser".into(),
            url: "https://example.com/view".into(),
            button: true,
        }];
        message.unsubscribe = Some(Unsubscribe {
            method: "one-click".into(),
            target: "https://example.com/unsub".into(),
        });

        database
            .replace_folder(&account.id, "inbox", &[message], None)
            .expect("replace inbox");

        let messages = database.list_messages(None).expect("messages");
        assert_eq!(messages[0].links.len(), 1);
        assert_eq!(messages[0].links[0].label, "View in browser");
        assert_eq!(messages[0].recipients, "william@gmail.com");
        assert_eq!(
            messages[0]
                .unsubscribe
                .as_ref()
                .map(|value| value.method.as_str()),
            Some("one-click")
        );

        let stored = database
            .unsubscribe(&messages[0].id)
            .expect("read unsubscribe")
            .expect("the message offers one");
        assert_eq!(stored.target, "https://example.com/unsub");
    }

    #[test]
    fn samples_never_return_after_the_last_account_is_removed() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_3", "google", "three@gmail.com", "Three")
            .expect("upsert account");

        database
            .delete_account(&account.id)
            .expect("delete account");
        assert!(database.list_accounts().expect("accounts").is_empty());

        {
            let mut connection = database.connection.lock().expect("lock database");
            providers::mock::seed_if_empty(&mut connection).expect("seed again");
        }

        assert!(database.list_accounts().expect("accounts").is_empty());
    }

    #[test]
    fn appending_a_page_keeps_the_first_page_and_advances_the_cursor() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_4", "google", "four@gmail.com", "Four")
            .expect("upsert account");

        let mut newest = fetched("newest", true);
        newest.received_at = "2026-11-27T10:00:00+03:00".into();
        let mut older = fetched("older", false);
        older.received_at = "2026-11-20T10:00:00+03:00".into();

        database
            .replace_folder(&account.id, "inbox", &[newest], Some("page-2"))
            .expect("first page");
        assert!(database
            .has_more_messages(Some(&account.id), "inbox")
            .expect("more"));
        assert_eq!(
            database
                .folder_cursor(&account.id, "inbox")
                .expect("cursor")
                .as_deref(),
            Some("page-2")
        );

        database
            .append_folder(&account.id, "inbox", &[older], None)
            .expect("second page");

        assert_eq!(database.list_messages(None).expect("messages").len(), 2);
        assert!(!database
            .has_more_messages(Some(&account.id), "inbox")
            .expect("done"));
        assert!(database
            .folder_cursor(&account.id, "inbox")
            .expect("cursor")
            .is_none());
    }

    #[test]
    fn refreshing_the_newest_page_keeps_older_pages() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_5", "google", "five@gmail.com", "Five")
            .expect("upsert account");

        let mut newest = fetched("newest", true);
        newest.received_at = "2026-11-27T10:00:00+03:00".into();
        let mut older = fetched("older", false);
        older.received_at = "2026-11-20T10:00:00+03:00".into();

        database
            .replace_folder(&account.id, "inbox", &[newest.clone()], Some("page-2"))
            .expect("first page");
        database
            .append_folder(&account.id, "inbox", &[older], Some("page-3"))
            .expect("second page");

        // A later refresh replaces the newest slice only.
        database
            .replace_folder(&account.id, "inbox", &[newest], Some("page-2b"))
            .expect("refresh");

        assert_eq!(database.list_messages(None).expect("messages").len(), 2);
    }

    #[test]
    fn folders_keep_separate_cursors_and_messages() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_6", "google", "six@gmail.com", "Six")
            .expect("upsert account");

        let mut sent = fetched("out", false);
        sent.folder = "sent".into();

        database
            .replace_folder(
                &account.id,
                "inbox",
                &[fetched("in", true)],
                Some("inbox-2"),
            )
            .expect("inbox page");
        database
            .replace_folder(&account.id, "sent", &[sent], Some("sent-2"))
            .expect("sent page");

        assert_eq!(
            database
                .folder_cursor(&account.id, "inbox")
                .expect("inbox cursor")
                .as_deref(),
            Some("inbox-2")
        );
        assert_eq!(
            database
                .folder_cursor(&account.id, "sent")
                .expect("sent cursor")
                .as_deref(),
            Some("sent-2")
        );

        let messages = database.list_messages(None).expect("messages");
        assert_eq!(messages.len(), 2);
        assert!(messages.iter().any(|message| message.folder == "sent"));
    }

    #[test]
    fn reports_a_missing_refresh_token_as_reconnect_required() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_2", "google", "two@gmail.com", "Two")
            .expect("upsert account");

        database
            .mark_needs_reconnect(&account.id, true)
            .expect("mark reconnect");
        let accounts = database.list_accounts().expect("accounts");

        assert!(accounts[0].needs_reconnect);
    }

    fn remote(id: &str, name: &str) -> RemoteLabel {
        RemoteLabel {
            id: id.into(),
            name: name.into(),
            kind: "user".into(),
            color: None,
        }
    }

    fn stored(database: &Database, id: &str) -> Mail {
        database
            .list_messages(None)
            .expect("messages")
            .into_iter()
            .find(|message| message.id == id)
            .expect("stored message")
    }

    #[test]
    fn actions_update_flags_folder_and_labels() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_7", "google", "seven@gmail.com", "Seven")
            .expect("upsert account");
        database
            .replace_folder(&account.id, "inbox", &[fetched("a", true)], None)
            .expect("inbox");

        let id = format!("{}:a", account.id);

        assert!(database.apply_action(&id, "star").expect("star"));
        let message = stored(&database, &id);
        assert!(message.starred);
        assert!(message.label_ids.iter().any(|label| label == "STARRED"));

        assert!(database.apply_action(&id, "important").expect("important"));
        let message = stored(&database, &id);
        assert!(message.important);
        assert!(message.label_ids.iter().any(|label| label == "IMPORTANT"));

        database.apply_action(&id, "unimportant").expect("unimportant");
        let message = stored(&database, &id);
        assert!(!message.important);
        assert!(!message.label_ids.iter().any(|label| label == "IMPORTANT"));

        database.apply_action(&id, "read").expect("read");
        database.apply_action(&id, "archive").expect("archive");
        let message = stored(&database, &id);
        assert!(!message.unread);
        assert_eq!(message.folder, "archive");
        assert!(!message.label_ids.iter().any(|label| label == "INBOX"));

        database.apply_action(&id, "trash").expect("trash");
        let message = stored(&database, &id);
        assert_eq!(message.folder, "trash");
        assert!(message.label_ids.iter().any(|label| label == "TRASH"));

        // A row that is already gone is not an error, an unknown action is.
        assert!(!database
            .apply_action(&format!("{}:missing", account.id), "star")
            .expect("missing row"));
        assert!(database.apply_action(&id, "explode").is_err());
    }

    #[test]
    fn permanent_delete_drops_the_row_and_clears_the_trash_page() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_9", "google", "nine@gmail.com", "Nine")
            .expect("upsert account");
        database
            .replace_folder(&account.id, "inbox", &[fetched("a", false)], None)
            .expect("inbox");

        let id = format!("{}:a", account.id);
        assert_eq!(
            database.message_folder(&id).expect("folder").as_deref(),
            Some("inbox")
        );

        database.apply_action(&id, "trash").expect("trash");
        assert_eq!(
            database.message_folder(&id).expect("folder").as_deref(),
            Some("trash")
        );

        database.remove_message(&id).expect("remove");
        assert!(database.message_folder(&id).expect("folder").is_none());

        // Clearing a folder drops its rows and its paging cursor together, so
        // the next sync rebuilds Trash from the provider.
        let mut trashed = fetched("b", false);
        trashed.folder = "trash".into();
        trashed.label_ids = vec!["TRASH".into()];
        database
            .replace_folder(&account.id, "trash", &[trashed], Some("cursor-1"))
            .expect("trash page");

        database.clear_folder(&account.id, "trash").expect("clear");
        assert!(database.list_messages(None).expect("messages").is_empty());
        assert!(database
            .folder_cursor(&account.id, "trash")
            .expect("cursor")
            .is_none());
    }

    #[test]
    fn labels_are_stored_counted_and_renamed() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_8", "google", "eight@gmail.com", "Eight")
            .expect("upsert account");
        database
            .replace_folder(
                &account.id,
                "inbox",
                &[fetched("a", true), fetched("b", false)],
                None,
            )
            .expect("inbox");

        let created = database
            .upsert_label(&account.id, &remote("Label_1", "Jobs"))
            .expect("upsert label");
        assert_eq!(created.id, format!("{}:Label_1", account.id));
        assert_eq!(created.count, 0);

        let message_id = format!("{}:a", account.id);
        let mut labels = database
            .message_labels(&message_id)
            .expect("message labels")
            .expect("stored row");
        labels.push("Label_1".into());
        database
            .set_message_labels(&message_id, &labels)
            .expect("set labels");

        let labels = database.list_labels(Some(&account.id)).expect("labels");
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].count, 1);

        database
            .rename_label(&format!("{}:Label_1", account.id), "Applications")
            .expect("rename label");
        let labels = database.list_labels(Some(&account.id)).expect("labels");
        assert_eq!(labels[0].name, "Applications");
    }

    #[test]
    fn refreshing_labels_drops_ones_gmail_removed() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_9", "google", "nine@gmail.com", "Nine")
            .expect("upsert account");

        database
            .replace_labels(
                &account.id,
                &[remote("Label_1", "Jobs"), remote("Label_2", "Travel")],
            )
            .expect("first refresh");
        assert_eq!(
            database
                .list_labels(Some(&account.id))
                .expect("labels")
                .len(),
            2
        );

        database
            .replace_labels(&account.id, &[remote("Label_1", "Jobs")])
            .expect("second refresh");
        let labels = database.list_labels(Some(&account.id)).expect("labels");
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].name, "Jobs");
    }

    #[test]
    fn attachments_are_stored_replaced_and_scoped_to_their_message() {
        use crate::providers::FetchedAttachment;

        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_10", "google", "ten@gmail.com", "Ten")
            .expect("upsert account");

        let mut message = fetched("with-file", false);
        message.has_attachments = true;
        message.attachments = vec![FetchedAttachment {
            provider_id: "att-1".into(),
            filename: "Report.pdf".into(),
            mime_type: "application/pdf".into(),
            size: 2048,
        }];
        database
            .replace_folder(&account.id, "inbox", &[message], None)
            .expect("inbox");

        let id = format!("{}:with-file", account.id);
        let message = stored(&database, &id);
        assert!(message.attachment);
        assert_eq!(message.attachments.len(), 1);
        assert_eq!(message.attachments[0].name, "Report.pdf");
        assert_eq!(message.attachments[0].size, 2048);

        // The id is only accepted together with the message it belongs to.
        assert!(database.attachment(&id, "att-1").expect("lookup").is_some());
        assert!(database
            .attachment(&id, "missing")
            .expect("lookup")
            .is_none());

        // A refresh replaces the metadata instead of duplicating the files.
        let mut refreshed = fetched("with-file", false);
        refreshed.has_attachments = true;
        refreshed.attachments = vec![
            FetchedAttachment {
                provider_id: "att-1".into(),
                filename: "Report.pdf".into(),
                mime_type: "application/pdf".into(),
                size: 2048,
            },
            FetchedAttachment {
                provider_id: "att-2".into(),
                filename: "Notes.txt".into(),
                mime_type: "text/plain".into(),
                size: 12,
            },
        ];
        database
            .replace_folder(&account.id, "inbox", &[refreshed], None)
            .expect("refresh");

        let message = stored(&database, &id);
        assert_eq!(message.attachments.len(), 2);
        assert_eq!(message.attachments[1].name, "Notes.txt");
    }

    #[test]
    fn a_send_report_moves_from_pending_to_accepted() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_11", "google", "eleven@gmail.com", "Eleven")
            .expect("upsert account");

        let id = database
            .begin_send(
                &account.id,
                "friend@example.com",
                "",
                "",
                "A reportable message",
            )
            .expect("begin send");
        let pending = database
            .send_report(&id)
            .expect("read report")
            .expect("stored report");
        assert_eq!(pending.status, "pending");
        assert!(pending.message_id.is_empty());

        database
            .finish_send(
                &id,
                &account.id,
                Some("m1"),
                Some("t1"),
                "<abc@mail.gmail.com>",
            )
            .expect("finish send");

        let accepted = database
            .send_report(&id)
            .expect("read report")
            .expect("stored report");
        assert_eq!(accepted.status, "accepted");
        assert_eq!(accepted.message_id, format!("{}:m1", account.id));
        assert_eq!(accepted.thread_id, "t1");
        assert_eq!(
            database.list_send_reports(Some(&account.id)).expect("list").len(),
            1
        );
    }

    #[test]
    fn a_bounce_marks_the_send_it_references() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_12", "google", "twelve@gmail.com", "Twelve")
            .expect("upsert account");

        let id = database
            .begin_send(&account.id, "missing@example.com", "", "", "Hello")
            .expect("begin send");
        database
            .finish_send(
                &id,
                &account.id,
                Some("m1"),
                None,
                "<abc@mail.gmail.com>",
            )
            .expect("finish send");

        let mut bounce = fetched("dsn", false);
        bounce.in_reply_to = "<abc@mail.gmail.com>".into();
        bounce.bounce = Some(providers::BounceInfo {
            recipients: "missing@example.com".into(),
            status: "5.1.1".into(),
            detail: "550 5.1.1 The address does not exist.".into(),
        });
        database
            .replace_folder(&account.id, "inbox", &[bounce], None)
            .expect("inbox with bounce");

        let report = database
            .send_report(&id)
            .expect("read report")
            .expect("stored report");
        assert_eq!(report.status, "bounced");
        assert_eq!(report.bounce_status, "5.1.1");
        assert_eq!(report.bounce_recipients, "missing@example.com");
        assert_eq!(
            report.bounce_message_id,
            format!("{}:dsn", account.id)
        );
    }

    #[test]
    fn a_bounce_without_a_reference_matches_by_recipient() {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_13", "google", "thirteen@gmail.com", "Thirteen")
            .expect("upsert account");

        let id = database
            .begin_send(&account.id, "gone@example.com", "", "", "Hello")
            .expect("begin send");
        database
            .finish_send(&id, &account.id, Some("m1"), None, "")
            .expect("finish send");

        let mut bounce = fetched("dsn", false);
        bounce.bounce = Some(providers::BounceInfo {
            recipients: "gone@example.com".into(),
            status: "5.2.1".into(),
            detail: "Mailbox disabled.".into(),
        });
        database
            .replace_folder(&account.id, "inbox", &[bounce], None)
            .expect("inbox with bounce");

        let report = database
            .send_report(&id)
            .expect("read report")
            .expect("stored report");
        assert_eq!(report.status, "bounced");
    }

    #[test]
    fn notification_settings_start_at_the_documented_defaults() {
        let database = in_memory();
        let settings = database.notification_settings().expect("read defaults");

        assert_eq!(
            settings,
            NotificationSettings {
                desktop: true,
                preview: true,
                scope: "inbox_spam".into(),
                background: true,
            }
        );
    }

    #[test]
    fn notification_settings_round_trip() {
        let database = in_memory();
        let saved = NotificationSettings {
            desktop: false,
            preview: false,
            scope: "spam".into(),
            background: false,
        };
        database
            .set_notification_settings(&saved)
            .expect("save settings");

        assert_eq!(database.notification_settings().expect("read settings"), saved);
    }

    #[test]
    fn notification_settings_reject_an_unknown_scope() {
        let database = in_memory();
        let invalid = NotificationSettings {
            desktop: true,
            preview: true,
            scope: "everything".into(),
            background: true,
        };

        let error = database
            .set_notification_settings(&invalid)
            .expect_err("scope must be rejected");
        assert!(matches!(error, AppError::InvalidData(_)));
        // A rejected write leaves the stored settings untouched.
        assert_eq!(
            database.notification_settings().expect("read settings").scope,
            "inbox_spam"
        );
    }

    #[test]
    fn notification_settings_ignore_a_stored_value_they_do_not_know() {
        let database = in_memory();
        database
            .set_setting("notify.scope", "everything")
            .expect("store unknown scope");
        database
            .set_setting("notify.desktop", "yes")
            .expect("store unknown switch");

        let settings = database.notification_settings().expect("read settings");
        assert_eq!(settings.scope, "inbox_spam");
        assert!(settings.desktop, "anything but 0 means enabled");
    }

    #[test]
    fn mark_notified_removes_the_ids_from_the_unnotified_list() {
        let database = in_memory();
        let ids = vec!["acc_gmail:m1".to_string(), "acc_gmail:m2".to_string()];

        let pending = database.unnotified_messages(&ids).expect("read pending");
        assert_eq!(&pending, &ids);

        database
            .mark_notified("acc_gmail", &ids)
            .expect("mark notified");
        assert!(database
            .unnotified_messages(&ids)
            .expect("read pending")
            .is_empty());

        // Only the new id is still pending.
        let more = vec!["acc_gmail:m3".to_string()];
        assert_eq!(
            database.unnotified_messages(&more).expect("read pending"),
            more
        );
    }

    #[test]
    fn mark_notified_is_idempotent() {
        let database = in_memory();
        let ids = vec!["acc_gmail:m1".to_string()];

        database
            .mark_notified("acc_gmail", &ids)
            .expect("first mark");
        database
            .mark_notified("acc_gmail", &ids)
            .expect("second mark");

        let counted: i64 = database
            .connection
            .lock()
            .expect("lock")
            .query_row("SELECT COUNT(*) FROM notified_messages", [], |row| {
                row.get(0)
            })
            .expect("count rows");
        assert_eq!(counted, 1);
    }

    #[test]
    fn prune_notified_only_drops_old_rows() {
        let database = in_memory();
        database
            .mark_notified("acc_gmail", &["acc_gmail:new".to_string()])
            .expect("mark new");
        database
            .connection
            .lock()
            .expect("lock")
            .execute(
                "INSERT INTO notified_messages (message_id, account_id, notified_at)
                 VALUES ('acc_gmail:old', 'acc_gmail', datetime('now', '-120 days'))",
                [],
            )
            .expect("insert an old row");

        database.prune_notified(90).expect("prune");

        let remaining = database
            .unnotified_messages(&["acc_gmail:new".to_string(), "acc_gmail:old".to_string()])
            .expect("read pending");
        assert_eq!(remaining, vec!["acc_gmail:old".to_string()]);
    }

    /// One account with four Inbox rows covering the matching rules.
    fn blocked_fixture() -> (Database, Account) {
        let database = in_memory();
        let account = database
            .upsert_oauth_account("google_block", "google", "me@gmail.com", "Me")
            .expect("upsert account");

        let mut exact = fetched("exact", true);
        exact.address = "trip@trip.com".into();
        let mut subdomain = fetched("sub", true);
        subdomain.address = "alert@mail.trip.com".into();
        let mut other = fetched("other", true);
        other.address = "sara@example.com".into();
        let mut no_at = fetched("no-at", true);
        no_at.address = "bademail".into();

        database
            .replace_folder(&account.id, "inbox", &[exact, subdomain, other, no_at], None)
            .expect("inbox page");

        let mut sent = fetched("sent-trip", false);
        sent.address = "trip@trip.com".into();
        sent.folder = "sent".into();
        database
            .replace_folder(&account.id, "sent", &[sent], None)
            .expect("sent page");

        (database, account)
    }

    #[test]
    fn a_domain_rule_hides_only_that_domain_and_survives_a_refresh() {
        let (database, account) = blocked_fixture();

        database
            .add_blocked_sender(&account.id, "domain", "trip.com", "2026-12-01T00:00:00Z")
            .expect("add rule");

        let message = stored(&database, "google_block:exact");
        assert!(message.blocked);
        // A subdomain is not the same domain, and a sender with no `@` must not
        // match a domain rule.
        assert!(!stored(&database, "google_block:sub").blocked);
        assert!(!stored(&database, "google_block:no-at").blocked);
        assert!(!stored(&database, "google_block:other").blocked);
        // Sent mail is never hidden.
        assert!(!stored(&database, "google_block:sent-trip").blocked);

        // INSERT OR REPLACE resets every named column; the flag must come back.
        database
            .replace_folder(
                &account.id,
                "inbox",
                &[{
                    let mut message = fetched("exact", true);
                    message.address = "trip@trip.com".into();
                    message
                }],
                None,
            )
            .expect("refresh");
        assert!(stored(&database, "google_block:exact").blocked);
    }

    #[test]
    fn an_address_rule_hides_that_address_and_removal_restores_it() {
        let (database, account) = blocked_fixture();

        let rule = database
            .add_blocked_sender(&account.id, "address", "trip@trip.com", "2026-12-01T00:00:00Z")
            .expect("add rule");
        assert!(stored(&database, "google_block:exact").blocked);
        assert!(!stored(&database, "google_block:sub").blocked);
        assert_eq!(database.blocked_total(&account.id).expect("count"), 1);

        let targets = database
            .blocked_inbox_targets(&account.id)
            .expect("targets");
        assert_eq!(
            targets,
            vec![("google_block:exact".to_string(), "exact".to_string())]
        );

        assert!(database.remove_blocked_sender(&rule).expect("remove"));
        assert!(!stored(&database, "google_block:exact").blocked);
        assert_eq!(database.blocked_total(&account.id).expect("count"), 0);
        assert!(database
            .blocked_inbox_targets(&account.id)
            .expect("targets")
            .is_empty());
        assert!(!database.remove_blocked_sender(&rule).expect("gone"));
    }

    #[test]
    fn blocked_among_reports_only_the_hidden_ids() {
        let (database, account) = blocked_fixture();
        database
            .add_blocked_sender(&account.id, "domain", "trip.com", "2026-12-01T00:00:00Z")
            .expect("add rule");

        let found = database
            .blocked_among(
                &account.id,
                &[
                    "google_block:exact".to_string(),
                    "google_block:other".to_string(),
                ],
            )
            .expect("look up");
        assert_eq!(
            found,
            std::collections::HashSet::from(["google_block:exact".to_string()])
        );
        assert!(database
            .blocked_among(&account.id, &[])
            .expect("empty")
            .is_empty());
    }

    #[test]
    fn switching_the_folder_does_not_hide_archived_mail_twice() {
        // The flag is derived from the sender only, so a folder change keeps it.
        let (database, account) = blocked_fixture();
        database
            .add_blocked_sender(&account.id, "address", "trip@trip.com", "2026-12-01T00:00:00Z")
            .expect("add rule");

        database
            .apply_action("google_block:exact", "archive")
            .expect("archive");

        let message = stored(&database, "google_block:exact");
        assert_eq!(message.folder, "archive");
        assert!(message.blocked);
    }
}
