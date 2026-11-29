use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::AppError;

/// Schema version handled by this build.
///
/// The archive tracks its own version in `archive_meta`, not SQLite's
/// `PRAGMA user_version`: it migrates on its own schedule, independently of
/// the working cache in `mailflow.db`.
pub const SCHEMA_VERSION: i64 = 1;

/// 50 MB per file, until the person changes the cap in Settings.
pub const DEFAULT_MAX_ATTACHMENT_BYTES: i64 = 50 * 1024 * 1024;

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS archive_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE archive_accounts (
  account_id        TEXT PRIMARY KEY,
  provider_kind     TEXT NOT NULL,
  email             TEXT NOT NULL,
  display_name      TEXT NOT NULL DEFAULT '',
  first_archived_at TEXT NOT NULL DEFAULT '',
  last_archived_at  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE archive_messages (
  account_id      TEXT NOT NULL,
  provider_id     TEXT NOT NULL,
  thread_id       TEXT NOT NULL DEFAULT '',
  rfc_message_id  TEXT NOT NULL DEFAULT '',
  in_reply_to     TEXT NOT NULL DEFAULT '',
  references_hdr  TEXT NOT NULL DEFAULT '',
  folder          TEXT NOT NULL DEFAULT '',
  sender_name     TEXT NOT NULL DEFAULT '',
  sender_addr     TEXT NOT NULL DEFAULT '',
  recipients      TEXT NOT NULL DEFAULT '',
  cc              TEXT NOT NULL DEFAULT '',
  subject         TEXT NOT NULL DEFAULT '',
  preview         TEXT NOT NULL DEFAULT '',
  received_at     TEXT NOT NULL DEFAULT '',
  is_read         INTEGER NOT NULL DEFAULT 0,
  is_starred      INTEGER NOT NULL DEFAULT 0,
  is_important    INTEGER NOT NULL DEFAULT 0,
  has_attachments INTEGER NOT NULL DEFAULT 0,
  label_ids       TEXT NOT NULL DEFAULT '',
  body_text       TEXT NOT NULL DEFAULT '',
  body_html       TEXT NOT NULL DEFAULT '',
  links           TEXT NOT NULL DEFAULT '[]',
  unsubscribe     TEXT NOT NULL DEFAULT '',
  source          TEXT NOT NULL DEFAULT '',
  archived_at     TEXT NOT NULL,
  last_seen_at    TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (account_id, provider_id)
);

CREATE INDEX archive_messages_received
  ON archive_messages (account_id, received_at DESC);
CREATE INDEX archive_messages_sender
  ON archive_messages (account_id, sender_addr);
CREATE INDEX archive_messages_folder
  ON archive_messages (account_id, folder);

CREATE TABLE archive_attachments (
  account_id    TEXT NOT NULL,
  provider_id   TEXT NOT NULL,
  attachment_id TEXT NOT NULL,
  filename      TEXT NOT NULL,
  mime_type     TEXT NOT NULL DEFAULT '',
  size_bytes    INTEGER NOT NULL DEFAULT 0,
  is_inline     INTEGER NOT NULL DEFAULT 0,
  sha256        TEXT NOT NULL DEFAULT '',
  relative_path TEXT NOT NULL DEFAULT '',
  state         TEXT NOT NULL DEFAULT 'metadata',
  error         TEXT NOT NULL DEFAULT '',
  archived_at   TEXT NOT NULL,
  PRIMARY KEY (account_id, provider_id, attachment_id)
);

CREATE INDEX archive_attachments_sha
  ON archive_attachments (sha256);

CREATE TABLE archive_folder_state (
  account_id  TEXT NOT NULL,
  folder      TEXT NOT NULL,
  cursor      TEXT NOT NULL DEFAULT '',
  completed   INTEGER NOT NULL DEFAULT 0,
  archived    INTEGER NOT NULL DEFAULT 0,
  last_run_at TEXT NOT NULL DEFAULT '',
  last_error  TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (account_id, folder)
);

CREATE TABLE archive_rules (
  id          TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL,
  pattern     TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  last_run_at TEXT NOT NULL DEFAULT '',
  archived    INTEGER NOT NULL DEFAULT 0,
  last_error  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE archive_rule_state (
  rule_id     TEXT PRIMARY KEY,
  cursor      TEXT NOT NULL DEFAULT '',
  completed   INTEGER NOT NULL DEFAULT 0,
  archived    INTEGER NOT NULL DEFAULT 0,
  last_run_at TEXT NOT NULL DEFAULT ''
);

CREATE TABLE archive_runs (
  id          TEXT PRIMARY KEY,
  kind        TEXT NOT NULL,
  account_id  TEXT NOT NULL DEFAULT '',
  target      TEXT NOT NULL DEFAULT '',
  status      TEXT NOT NULL,
  archived    INTEGER NOT NULL DEFAULT 0,
  skipped     INTEGER NOT NULL DEFAULT 0,
  error       TEXT NOT NULL DEFAULT '',
  started_at  TEXT NOT NULL,
  finished_at TEXT NOT NULL DEFAULT ''
);
"#;

/// Opens the archive database, applies its connection settings, and migrates it.
pub fn open(path: &Path) -> Result<Connection, AppError> {
    let connection = Connection::open(path)?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA foreign_keys = OFF;",
    )?;
    apply(&connection)?;
    Ok(connection)
}

/// Brings the schema up to `SCHEMA_VERSION`, one step at a time.
pub fn apply(connection: &Connection) -> Result<(), AppError> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS archive_meta (
           key   TEXT PRIMARY KEY,
           value TEXT NOT NULL
         );",
    )?;

    let current = meta(connection, "schema_version")?
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0);

    if current > SCHEMA_VERSION {
        return Err(AppError::Config(format!(
            "This archive was written by a newer version of MailFlow (schema {current}). Update MailFlow to open it."
        )));
    }

    if current < 1 {
        connection.execute_batch(SCHEMA_V1)?;
        set_meta(connection, "schema_version", &SCHEMA_VERSION.to_string())?;
    }

    connection.execute(
        "INSERT OR IGNORE INTO archive_meta (key, value) VALUES ('max_attachment_bytes', ?1)",
        [DEFAULT_MAX_ATTACHMENT_BYTES.to_string()],
    )?;

    Ok(())
}

pub fn meta(connection: &Connection, key: &str) -> Result<Option<String>, AppError> {
    Ok(connection
        .query_row(
            "SELECT value FROM archive_meta WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn set_meta(connection: &Connection, key: &str, value: &str) -> Result<(), AppError> {
    connection.execute(
        "INSERT INTO archive_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> Connection {
        Connection::open_in_memory().expect("in-memory database")
    }

    #[test]
    fn migration_is_idempotent_and_sets_the_version() {
        let connection = memory();
        apply(&connection).expect("first migration");
        apply(&connection).expect("second migration");

        assert_eq!(
            meta(&connection, "schema_version").unwrap().as_deref(),
            Some("1")
        );
        assert_eq!(
            meta(&connection, "max_attachment_bytes")
                .unwrap()
                .as_deref(),
            Some(DEFAULT_MAX_ATTACHMENT_BYTES.to_string().as_str())
        );

        let tables: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name LIKE 'archive_%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 8);
    }

    #[test]
    fn a_newer_schema_is_refused_instead_of_downgraded() {
        let connection = memory();
        apply(&connection).unwrap();
        set_meta(&connection, "schema_version", "99").unwrap();

        let error = apply(&connection).expect_err("newer schema must be refused");
        assert!(error.to_string().contains("newer version"));
    }
}
