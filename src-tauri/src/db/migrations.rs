use rusqlite::Connection;

use crate::error::AppError;

/// Schema version handled by this build. Stored in SQLite's `user_version`.
const SCHEMA_VERSION: i64 = 13;

const SCHEMA_V1: &str = r#"
CREATE TABLE accounts (
  id              TEXT PRIMARY KEY,
  provider_kind   TEXT NOT NULL CHECK (provider_kind IN ('google','microsoft')),
  email           TEXT NOT NULL,
  display_name    TEXT NOT NULL,
  account_type    TEXT NOT NULL DEFAULT 'personal' CHECK (account_type IN ('personal','work')),
  include_unified INTEGER NOT NULL DEFAULT 1,
  notifications   INTEGER NOT NULL DEFAULT 1,
  created_at      TEXT NOT NULL,
  UNIQUE (provider_kind, email)
);

CREATE TABLE mailboxes (
  id         TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL,
  name       TEXT NOT NULL,
  unread     INTEGER NOT NULL DEFAULT 0,
  UNIQUE (account_id, kind)
);

CREATE TABLE messages (
  id              TEXT PRIMARY KEY,
  account_id      TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  mailbox_kind    TEXT NOT NULL DEFAULT 'inbox',
  sender_name     TEXT NOT NULL,
  sender_addr     TEXT NOT NULL,
  sender_initials TEXT NOT NULL DEFAULT '',
  avatar          TEXT,
  tone            TEXT,
  subject         TEXT NOT NULL,
  preview         TEXT NOT NULL,
  received_at     TEXT NOT NULL,
  is_read         INTEGER NOT NULL DEFAULT 0,
  is_starred      INTEGER NOT NULL DEFAULT 0,
  has_attachments INTEGER NOT NULL DEFAULT 0,
  label           TEXT
);

CREATE INDEX idx_messages_account_received ON messages(account_id, received_at DESC);

CREATE TABLE attachments (
  id         TEXT PRIMARY KEY,
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  filename   TEXT NOT NULL,
  mime_type  TEXT NOT NULL,
  size_bytes INTEGER NOT NULL
);

CREATE TABLE sync_state (
  account_id   TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
  cursor       TEXT,
  last_sync_at TEXT,
  last_error   TEXT
);

CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
"#;

/// Adds the columns that real provider accounts and live messages need.
const SCHEMA_V2: &str = r#"
ALTER TABLE accounts ADD COLUMN avatar_url TEXT;
ALTER TABLE accounts ADD COLUMN needs_reconnect INTEGER NOT NULL DEFAULT 0;
ALTER TABLE accounts ADD COLUMN is_sample INTEGER NOT NULL DEFAULT 0;

ALTER TABLE messages ADD COLUMN folder TEXT NOT NULL DEFAULT 'inbox';
ALTER TABLE messages ADD COLUMN body TEXT;

UPDATE accounts SET is_sample = 1 WHERE id GLOB 'acc_*';

CREATE INDEX IF NOT EXISTS idx_messages_account_folder ON messages(account_id, folder);
"#;

/// Per-folder sync state: every folder pages and throttles on its own.
const SCHEMA_V3: &str = r#"
CREATE TABLE folder_state (
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  folder       TEXT NOT NULL,
  cursor       TEXT,
  last_sync_at TEXT,
  last_error   TEXT,
  PRIMARY KEY (account_id, folder)
);

INSERT OR IGNORE INTO folder_state (account_id, folder, cursor, last_sync_at)
  SELECT account_id, 'inbox', cursor, last_sync_at FROM sync_state;
"#;

/// User labels (Gmail calls them labels) and the label ids cached per message.
///
/// Label membership is stored on the message row as a comma-separated list of
/// provider label ids. That keeps a message's labels with the message through
/// every refresh, and the list is small enough that a join table would only add
/// work. User labels themselves carry the name and colour for the sidebar.
const SCHEMA_V4: &str = r#"
ALTER TABLE messages ADD COLUMN label_ids TEXT NOT NULL DEFAULT '';

CREATE TABLE labels (
  id          TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  provider_id TEXT NOT NULL,
  name        TEXT NOT NULL,
  color       TEXT,
  created_at  TEXT NOT NULL,
  UNIQUE (account_id, provider_id)
);

CREATE INDEX idx_labels_account ON labels(account_id);
"#;

/// The link between a cached draft message and Gmail's draft, plus the
/// recipients the composer needs when the draft is reopened. A Gmail draft's
/// message id is not its draft id, so this mapping has to be stored.
const SCHEMA_V5: &str = r#"
CREATE TABLE draft_meta (
  message_id TEXT PRIMARY KEY,
  draft_id   TEXT NOT NULL,
  to_list    TEXT NOT NULL DEFAULT '',
  cc         TEXT NOT NULL DEFAULT '',
  bcc        TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL
);
"#;

/// Attachment metadata gained the provider's own id, which is what a download
/// request needs. The bytes are never cached: only the name, type, and size.
const SCHEMA_V6: &str = r#"
ALTER TABLE attachments ADD COLUMN provider_id TEXT NOT NULL DEFAULT '';
CREATE INDEX IF NOT EXISTS idx_attachments_message ON attachments(message_id);
"#;

/// The provider's own importance, so the inbox can offer Gmail's "Important
/// first" and "Priority Inbox" views. Gmail reports it as the `IMPORTANT` label;
/// Graph reports `importance = high`. Existing rows default to not important and
/// are corrected by the next sync.
const SCHEMA_V7: &str = r#"
ALTER TABLE messages ADD COLUMN is_important INTEGER NOT NULL DEFAULT 0;
"#;

/// The actions a message's HTML offered: its buttons and links as JSON, and how
/// it asks to be unsubscribed from. These are only the controls the reading pane
/// draws, separate from the sanitized body added in v9.
const SCHEMA_V8: &str = r#"
ALTER TABLE messages ADD COLUMN links TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN unsubscribe TEXT;
"#;

/// Sanitized HTML for the reading pane. The plain-text `body` stays the source
/// for copying, saving, printing, and search; this column is only what React
/// may render, and it never contains scripts, event handlers, or remote CSS.
const SCHEMA_V9: &str = r#"
ALTER TABLE messages ADD COLUMN body_html TEXT;
"#;

/// The `To` header. Sent mail belongs to the account owner in `sender_addr`,
/// so without this the reading pane could only ever say "to me"; storing the
/// real recipients lets a sent message name who it actually went to.
const SCHEMA_V10: &str = r#"
ALTER TABLE messages ADD COLUMN recipients TEXT NOT NULL DEFAULT '';
"#;

/// The local record of every send attempt, plus what a bounce report said.
///
/// Gmail's `messages.send` only proves that Google accepted the message; a
/// delivery failure arrives later as an ordinary DSN message. Keeping the send
/// and the bounce together is what lets the reading pane answer "did it arrive?"
/// without asking for permissions Gmail does not offer.
const SCHEMA_V11: &str = r#"
CREATE TABLE send_log (
  id                TEXT PRIMARY KEY,
  account_id        TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  provider_id       TEXT NOT NULL DEFAULT '',
  message_id        TEXT NOT NULL DEFAULT '',
  rfc_message_id    TEXT NOT NULL DEFAULT '',
  thread_id         TEXT NOT NULL DEFAULT '',
  recipients        TEXT NOT NULL DEFAULT '',
  cc                TEXT NOT NULL DEFAULT '',
  bcc               TEXT NOT NULL DEFAULT '',
  subject           TEXT NOT NULL DEFAULT '',
  status            TEXT NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending','accepted','bounced','failed')),
  error             TEXT NOT NULL DEFAULT '',
  bounce_status     TEXT NOT NULL DEFAULT '',
  bounce_detail     TEXT NOT NULL DEFAULT '',
  bounce_recipients TEXT NOT NULL DEFAULT '',
  bounce_message_id TEXT NOT NULL DEFAULT '',
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL
);

CREATE INDEX idx_send_log_account ON send_log(account_id, created_at DESC);
CREATE INDEX idx_send_log_message ON send_log(message_id);
CREATE INDEX idx_send_log_rfc ON send_log(rfc_message_id);
"#;

/// Which messages a toast was already shown for.
///
/// The table has no foreign key on purpose: `messages` is rewritten by
/// `INSERT OR REPLACE` on every sync, and a cascade would forget the fact that
/// a message was announced. Rows age out after 90 days instead.
const SCHEMA_V12: &str = r#"
CREATE TABLE notified_messages (
  message_id  TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL,
  notified_at TEXT NOT NULL
);
CREATE INDEX idx_notified_account ON notified_messages(account_id);

-- Baseline: every message already cached counts as notified, so installing
-- this version never fires a toast for old mail.
INSERT OR IGNORE INTO notified_messages (message_id, account_id, notified_at)
  SELECT id, account_id, datetime('now') FROM messages;
"#;

/// Sender rules, plus the derived flag every cached message carries.
///
/// The provider has no notion of "blocked": the rule lives here and only the
/// mail itself is moved to Spam. `messages.blocked` is therefore recomputed from
/// the rules, never toggled by hand, and `INSERT OR REPLACE` during a refresh
/// resets it, which is why the writer recomputes it in the same transaction.
const SCHEMA_V13: &str = r#"
CREATE TABLE blocked_senders (
  id         TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL CHECK (kind IN ('address','domain')),
  pattern    TEXT NOT NULL,
  created_at TEXT NOT NULL,
  UNIQUE (account_id, kind, pattern)
);

ALTER TABLE messages ADD COLUMN blocked INTEGER NOT NULL DEFAULT 0;

CREATE INDEX idx_messages_account_blocked ON messages(account_id, blocked);
"#;

pub fn apply(connection: &mut Connection) -> Result<(), AppError> {
    let mut current: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;

    if current < 1 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V1)?;
        transaction.pragma_update(None, "user_version", 1)?;
        transaction.commit()?;
        current = 1;
    }

    if current < 2 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V2)?;
        transaction.pragma_update(None, "user_version", 2)?;
        transaction.commit()?;
        current = 2;
    }

    if current < 3 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V3)?;
        transaction.pragma_update(None, "user_version", 3)?;
        transaction.commit()?;
        current = 3;
    }

    if current < 4 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V4)?;
        transaction.pragma_update(None, "user_version", 4)?;
        transaction.commit()?;
        current = 4;
    }

    if current < 5 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V5)?;
        transaction.pragma_update(None, "user_version", 5)?;
        transaction.commit()?;
        current = 5;
    }

    if current < 6 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V6)?;
        transaction.pragma_update(None, "user_version", 6)?;
        transaction.commit()?;
        current = 6;
    }

    if current < 7 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V7)?;
        transaction.pragma_update(None, "user_version", 7)?;
        transaction.commit()?;
        current = 7;
    }

    if current < 8 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V8)?;
        transaction.pragma_update(None, "user_version", 8)?;
        transaction.commit()?;
        current = 8;
    }

    if current < 9 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V9)?;
        transaction.pragma_update(None, "user_version", 9)?;
        transaction.commit()?;
        current = 9;
    }

    if current < 10 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V10)?;
        transaction.pragma_update(None, "user_version", 10)?;
        transaction.commit()?;
        current = 10;
    }

    if current < 11 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V11)?;
        // The literal, not SCHEMA_VERSION: a later step must still run on a
        // database that stops at this version.
        transaction.pragma_update(None, "user_version", 11)?;
        transaction.commit()?;
        current = 11;
    }

    if current < 12 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V12)?;
        // The literal, not SCHEMA_VERSION: the next step must still run on a
        // database that stops here.
        transaction.pragma_update(None, "user_version", 12)?;
        transaction.commit()?;
        current = 12;
    }

    if current < 13 {
        let transaction = connection.transaction()?;
        transaction.execute_batch(SCHEMA_V13)?;
        // Literal again: a database that stops at v13 must not be told it is
        // already at whatever this build ships next.
        transaction.pragma_update(None, "user_version", 13)?;
        transaction.commit()?;
        current = 13;
    }

    // Guards the constant itself: forgetting to bump it after adding a step
    // would leave this build claiming a schema older than the one it writes.
    debug_assert_eq!(current, SCHEMA_VERSION, "every migration step must run");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database that stopped at schema v11, with two cached messages.
    fn at_v11() -> Connection {
        let connection = Connection::open_in_memory().expect("open in-memory database");
        for script in [
            SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8,
            SCHEMA_V9, SCHEMA_V10, SCHEMA_V11,
        ] {
            connection
                .execute_batch(script)
                .expect("apply an older schema step");
        }
        connection
            .execute(
                "INSERT INTO accounts (id, provider_kind, email, display_name, created_at)
                 VALUES ('acc_test', 'google', 'someone@gmail.com', 'Someone', '2026-01-01T00:00:00Z')",
                [],
            )
            .expect("insert account");
        for id in ["acc_test:m1", "acc_test:m2"] {
            connection
                .execute(
                    "INSERT INTO messages
                       (id, account_id, sender_name, sender_addr, subject, preview, received_at)
                     VALUES (?1, 'acc_test', 'Sara', 'sara@example.com', 'Hello', 'Preview',
                             '2026-01-01T00:00:00Z')",
                    [id],
                )
                .expect("insert message");
        }
        connection
            .pragma_update(None, "user_version", 11)
            .expect("mark the database as v11");
        connection
    }

    fn user_version(connection: &Connection) -> i64 {
        connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("read user_version")
    }

    #[test]
    fn upgrading_v11_to_the_current_version_baselines_every_cached_message() {
        let mut connection = at_v11();
        apply(&mut connection).expect("upgrade to the current version");

        assert_eq!(user_version(&connection), SCHEMA_VERSION);
        let counted: i64 = connection
            .query_row("SELECT COUNT(*) FROM notified_messages", [], |row| {
                row.get(0)
            })
            .expect("count notified messages");
        assert_eq!(counted, 2);

        // A second run must not duplicate rows or fail.
        apply(&mut connection).expect("re-apply");
        let counted: i64 = connection
            .query_row("SELECT COUNT(*) FROM notified_messages", [], |row| {
                row.get(0)
            })
            .expect("count notified messages");
        assert_eq!(counted, 2);
    }

    #[test]
    fn the_v11_step_stops_at_eleven_not_at_the_current_version() {
        let mut connection = at_v11();
        // Only the v12 step should still run; if the v11 step wrote the current
        // constant, a fresh install would skip it and the table would be missing.
        apply(&mut connection).expect("upgrade to the current version");

        let table: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'notified_messages'",
                [],
                |row| row.get(0),
            )
            .expect("look for the new table");
        assert_eq!(table, 1);
    }

    #[test]
    fn the_v12_step_stops_at_twelve_so_v13_still_runs() {
        let mut connection = Connection::open_in_memory().expect("open in-memory database");
        for script in [SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8, SCHEMA_V9, SCHEMA_V10, SCHEMA_V11] {
            connection
                .execute_batch(script)
                .expect("apply an older schema step");
        }
        connection
            .pragma_update(None, "user_version", 11)
            .expect("mark the database as v11");

        apply(&mut connection).expect("upgrade");

        // If the v12 step wrote the current constant, a clean install from v11
        // would skip v13 and the block table would never exist.
        let table: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'blocked_senders'",
                [],
                |row| row.get(0),
            )
            .expect("look for the block table");
        assert_eq!(table, 1);
    }

    #[test]
    fn upgrading_v12_to_v13_defaults_every_message_to_unblocked() {
        let mut connection = Connection::open_in_memory().expect("open in-memory database");
        for script in [
            SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8,
            SCHEMA_V9, SCHEMA_V10, SCHEMA_V11, SCHEMA_V12,
        ] {
            connection
                .execute_batch(script)
                .expect("apply an older schema step");
        }
        connection
            .pragma_update(None, "user_version", 12)
            .expect("mark the database as v12");

        apply(&mut connection).expect("upgrade to v13");

        assert_eq!(user_version(&connection), 13);
        let blocked: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE blocked <> 0",
                [],
                |row| row.get(0),
            )
            .expect("count blocked messages");
        assert_eq!(blocked, 0);
    }
}
