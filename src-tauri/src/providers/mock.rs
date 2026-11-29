use chrono::{Days, Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;

/// Sample mailbox content used until a real account is connected.
///
/// It mirrors the bundled frontend fixtures so the desktop build and the
/// browser build look identical, and it never touches the network.

struct SeedAccount {
    id: &'static str,
    kind: &'static str,
    email: &'static str,
    name: &'static str,
    account_type: &'static str,
    unread: i64,
}

const ACCOUNTS: &[SeedAccount] = &[
    SeedAccount {
        id: "acc_gmail",
        kind: "google",
        email: "william@gmail.com",
        name: "Gmail",
        account_type: "personal",
        unread: 12,
    },
    SeedAccount {
        id: "acc_outlook",
        kind: "microsoft",
        email: "william@outlook.com",
        name: "Outlook",
        account_type: "work",
        unread: 8,
    },
];

struct SeedMessage {
    id: &'static str,
    account_id: &'static str,
    sender: &'static str,
    address: &'static str,
    initials: &'static str,
    tone: Option<&'static str>,
    subject: &'static str,
    preview: &'static str,
    days_ago: u64,
    hour: u32,
    minute: u32,
    unread: bool,
    starred: bool,
    important: bool,
    attachment: bool,
    label: Option<&'static str>,
}

const MESSAGES: &[SeedMessage] = &[
    SeedMessage {
        id: "1",
        account_id: "acc_gmail",
        sender: "Sarah Johnson",
        address: "sarah@formstudio.co",
        initials: "SJ",
        tone: Some("rose"),
        subject: "Website redesign — ready for review",
        preview: "Hi William, I’m excited to share the latest designs…",
        days_ago: 0,
        hour: 10,
        minute: 42,
        unread: true,
        starred: false,
        important: true,
        attachment: true,
        label: Some("Design"),
    },
    SeedMessage {
        id: "2",
        account_id: "acc_outlook",
        sender: "Alex Morgan",
        address: "alex@acme.co",
        initials: "AM",
        tone: Some("blue"),
        subject: "A quick catch-up this week?",
        preview: "Hey William! Hope your week is off to a great…",
        days_ago: 0,
        hour: 10,
        minute: 18,
        unread: true,
        starred: true,
        important: true,
        attachment: false,
        label: Some("Work"),
    },
    SeedMessage {
        id: "3",
        account_id: "acc_gmail",
        sender: "Notion",
        address: "team@email.notion.so",
        initials: "N",
        tone: Some("brand"),
        subject: "Your workspace, a little more connected",
        preview: "The small improvements that make a big difference.",
        days_ago: 0,
        hour: 9,
        minute: 56,
        unread: true,
        starred: false,
        important: false,
        attachment: false,
        label: None,
    },
    SeedMessage {
        id: "4",
        account_id: "acc_outlook",
        sender: "Emily Chen",
        address: "emily@acme.co",
        initials: "EC",
        tone: Some("lilac"),
        subject: "Q4 marketing report is here",
        preview: "Hi team, sharing our performance highlights and…",
        days_ago: 0,
        hour: 9,
        minute: 30,
        unread: true,
        starred: false,
        important: true,
        attachment: true,
        label: Some("Work"),
    },
    SeedMessage {
        id: "6",
        account_id: "acc_gmail",
        sender: "Figma",
        address: "updates@figma.com",
        initials: "F",
        tone: Some("lilac"),
        subject: "A few things we think you’ll love",
        preview: "Your monthly dose of design inspiration is here.",
        days_ago: 0,
        hour: 8,
        minute: 45,
        unread: false,
        starred: false,
        important: false,
        attachment: false,
        label: None,
    },
    SeedMessage {
        id: "7",
        account_id: "acc_outlook",
        sender: "Michael Davis",
        address: "michael@acme.co",
        initials: "MD",
        tone: Some("blue"),
        subject: "Invoice #1042 — November 2026",
        preview: "Please find the invoice attached for this month’s…",
        days_ago: 1,
        hour: 17,
        minute: 40,
        unread: false,
        starred: true,
        important: true,
        attachment: true,
        label: Some("Work"),
    },
    SeedMessage {
        id: "8",
        account_id: "acc_gmail",
        sender: "Linear",
        address: "notifications@linear.app",
        initials: "L",
        tone: Some("brand"),
        subject: "Your team’s week, at a glance",
        preview: "12 issues completed. 3 projects moved forward.",
        days_ago: 1,
        hour: 16,
        minute: 10,
        unread: false,
        starred: false,
        important: false,
        attachment: false,
        label: None,
    },
    SeedMessage {
        id: "9",
        account_id: "acc_gmail",
        sender: "Olivia Parker",
        address: "olivia@formstudio.co",
        initials: "OP",
        tone: Some("rose"),
        subject: "Brand guidelines — final files",
        preview: "Everything is wrapped up and ready to share.",
        days_ago: 1,
        hour: 15,
        minute: 25,
        unread: true,
        starred: false,
        important: false,
        attachment: true,
        label: Some("Design"),
    },
];

/// Inserts the sample data exactly once in the lifetime of a database.
///
/// The `settings` flag is what makes it "once": keying off "no accounts exist"
/// resurrected the samples every time a person removed their last real account,
/// which looked like the app ignoring what they had just deleted.
pub fn seed_if_empty(connection: &mut Connection) -> Result<(), AppError> {
    let seeded = connection
        .query_row(
            "SELECT value FROM settings WHERE key = 'samples_seeded'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?;

    if seeded.is_some() {
        return Ok(());
    }

    // A database created before this flag existed may already hold accounts
    // (samples or real ones). Record the decision without inserting twice.
    let existing: i64 =
        connection.query_row("SELECT COUNT(*) FROM accounts", [], |row| row.get(0))?;
    if existing > 0 {
        connection.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('samples_seeded', '1')",
            [],
        )?;
        return Ok(());
    }

    let created_at = Local::now().to_rfc3339();
    let transaction = connection.transaction()?;

    for account in ACCOUNTS {
        transaction.execute(
            "INSERT INTO accounts
               (id, provider_kind, email, display_name, account_type, created_at, is_sample)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)",
            params![
                account.id,
                account.kind,
                account.email,
                account.name,
                account.account_type,
                created_at
            ],
        )?;

        transaction.execute(
            "INSERT INTO mailboxes (id, account_id, kind, name, unread)
             VALUES (?1, ?2, 'inbox', 'Inbox', ?3)",
            params![
                format!("mb_{}_inbox", account.id),
                account.id,
                account.unread
            ],
        )?;

        transaction.execute(
            "INSERT INTO sync_state (account_id, cursor, last_sync_at) VALUES (?1, NULL, ?2)",
            params![account.id, created_at],
        )?;
    }

    for message in MESSAGES {
        transaction.execute(
            "INSERT INTO messages
               (id, account_id, mailbox_kind, sender_name, sender_addr, sender_initials,
                avatar, tone, subject, preview, received_at, is_read, is_starred,
                is_important, has_attachments, label)
             VALUES (?1, ?2, 'inbox', ?3, ?4, ?5, NULL, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                message.id,
                message.account_id,
                message.sender,
                message.address,
                message.initials,
                message.tone,
                message.subject,
                message.preview,
                timestamp(message.days_ago, message.hour, message.minute),
                !message.unread,
                message.starred,
                message.important,
                message.attachment,
                message.label,
            ],
        )?;
    }

    transaction.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('samples_seeded', '1')",
        [],
    )?;

    transaction.commit()?;
    Ok(())
}

/// Builds an RFC 3339 timestamp for `days_ago` at a local wall-clock time.
fn timestamp(days_ago: u64, hour: u32, minute: u32) -> String {
    let now = Local::now();
    let date = now
        .date_naive()
        .checked_sub_days(Days::new(days_ago))
        .unwrap_or_else(|| now.date_naive());

    let naive = date
        .and_hms_opt(hour, minute, 0)
        .expect("seed times are valid clock values");

    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|moment| moment.to_rfc3339())
        .unwrap_or_else(|| now.to_rfc3339())
}
