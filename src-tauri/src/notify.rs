//! Windows toasts for mail that arrived while the app was open.
//!
//! Nothing here touches `sync`: a refresh reports what it fetched, and this
//! module decides whether a toast is due. Every failure is swallowed by the
//! caller, so a broken notification can never fail a sync.

use std::collections::HashSet;

use tauri_plugin_notification::NotificationExt;

use crate::db::{Database, StoredAccount};
use crate::error::AppError;
use crate::session::Session;
use crate::sync::{SyncReport, UnreadMail};

/// Only these folders are announced; the bell shows the same two.
const ALERT_FOLDERS: [&str; 2] = ["inbox", "spam"];
/// A toast is one line on a lock screen, so long values are clipped.
const MAX_SUBJECT_CHARS: usize = 80;
const MAX_SENDER_CHARS: usize = 40;
/// Announcement records older than this are dropped on the next sync.
const KEEP_NOTIFIED_DAYS: i64 = 90;

/// An unread message that may deserve a toast.
pub struct NewMail {
    /// "inbox" or "spam".
    pub folder: &'static str,
    pub sender: String,
    pub subject: String,
}

/// The title and body of one Windows toast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub title: String,
    pub body: String,
}

/// Groups new mail into at most one toast per folder.
///
/// Pure: no database, no window. A single message names its sender and subject
/// when previews are on; several are summarised, never listed one by one.
pub fn plan_toasts(mail: &[NewMail], preview: bool) -> Vec<Toast> {
    let mut toasts = Vec::new();

    for folder in ALERT_FOLDERS {
        let messages: Vec<&NewMail> = mail
            .iter()
            .filter(|message| message.folder == folder)
            .collect();
        if messages.is_empty() {
            continue;
        }

        let label = folder_label(folder);
        let count = messages.len();
        let title = if count == 1 {
            format!("{label} — new message")
        } else {
            format!("{label} — {count} new messages")
        };

        let body = if !preview {
            if count == 1 {
                "1 new message".to_string()
            } else {
                format!("{count} new messages")
            }
        } else if count == 1 {
            let message = messages[0];
            format!(
                "{}: {}",
                clip(&message.sender, MAX_SENDER_CHARS),
                clip(&message.subject, MAX_SUBJECT_CHARS)
            )
        } else {
            let senders: Vec<String> = messages
                .iter()
                .take(2)
                .map(|message| clip(&message.sender, MAX_SENDER_CHARS))
                .collect();
            if count > 2 {
                format!("{} +{} more", senders.join(", "), count - 2)
            } else {
                senders.join(", ")
            }
        };

        toasts.push(Toast { title, body });
    }

    toasts
}

/// Announces the unread mail a refresh brought in, once per message.
///
/// The record is written before any early return: mail that arrived while
/// notifications were off is never announced later, in a burst, when they are
/// turned back on.
pub fn notify_new_mail(
    app: &tauri::AppHandle,
    database: &Database,
    account_id: &str,
    folder: &str,
    report: &SyncReport,
) -> Result<(), AppError> {
    let folder = match supported_folder(folder) {
        Some(folder) => folder,
        None => return Ok(()),
    };
    if report.unread.is_empty() {
        return Ok(());
    }

    let settings = database.notification_settings()?;

    let candidates: Vec<(&UnreadMail, String)> = report
        .unread
        .iter()
        .map(|message| (message, format!("{account_id}:{}", message.provider_id)))
        .collect();
    let ids: Vec<String> = candidates.iter().map(|(_, id)| id.clone()).collect();

    let unnotified = database.unnotified_messages(&ids)?;
    if unnotified.is_empty() {
        return Ok(());
    }
    database.mark_notified(account_id, &unnotified)?;
    let _ = database.prune_notified(KEEP_NOTIFIED_DAYS);

    // A folder's first sync is its baseline, not news.
    if report.first_sync || !settings.desktop {
        return Ok(());
    }
    if !scope_allows(&settings.scope, folder) {
        return Ok(());
    }

    let pending: HashSet<&str> = unnotified.iter().map(String::as_str).collect();
    let new_mail: Vec<NewMail> = candidates
        .iter()
        .filter(|(_, id)| pending.contains(id.as_str()))
        .map(|(message, _)| NewMail {
            folder,
            sender: message.sender.clone(),
            subject: message.subject.clone(),
        })
        .collect();

    for toast in plan_toasts(&new_mail, settings.preview) {
        // A toast that Windows refuses is not a sync failure.
        let _ = app
            .notification()
            .builder()
            .title(&toast.title)
            .body(&toast.body)
            .show();
    }

    Ok(())
}

/// Syncs one folder and announces the unread mail it fetched.
///
/// The folder query and the background loop both call this, so the two paths
/// can never record or announce differently. A failure stays silent: `sync`
/// has already recorded it, and an unreachable mailbox is not news.
pub async fn sync_and_notify(
    app: &tauri::AppHandle,
    database: &Database,
    session: &Session,
    account: &StoredAccount,
    folder: &str,
    force: bool,
) {
    if let Ok(report) = crate::sync::sync_account(database, session, account, folder, force).await {
        let _ = notify_new_mail(app, database, &account.id, folder, &report);
    }
}

/// The raw folder key when this folder may be announced.
fn supported_folder(folder: &str) -> Option<&'static str> {
    match folder {
        "inbox" => Some("inbox"),
        "spam" => Some("spam"),
        _ => None,
    }
}

fn folder_label(folder: &str) -> &'static str {
    if folder == "spam" {
        "Spam"
    } else {
        "Inbox"
    }
}

fn scope_allows(scope: &str, folder: &str) -> bool {
    match scope {
        "inbox" => folder == "inbox",
        "spam" => folder == "spam",
        _ => true,
    }
}

/// Shortens a value on character boundaries, never inside a UTF-8 sequence.
fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped = String::new();
    for (index, character) in value.chars().enumerate() {
        if index == max_chars {
            clipped.push('…');
            return clipped;
        }
        clipped.push(character);
    }
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(folder: &'static str, sender: &str, subject: &str) -> NewMail {
        NewMail {
            folder,
            sender: sender.to_string(),
            subject: subject.to_string(),
        }
    }

    #[test]
    fn one_inbox_message_names_its_sender_and_subject() {
        let toasts = plan_toasts(&[mail("inbox", "Sara Ali", "Lunch on Friday?")], true);

        assert_eq!(
            toasts,
            vec![Toast {
                title: "Inbox — new message".into(),
                body: "Sara Ali: Lunch on Friday?".into(),
            }]
        );
    }

    #[test]
    fn several_messages_become_one_counted_toast() {
        let toasts = plan_toasts(
            &[
                mail("inbox", "Sara Ali", "One"),
                mail("inbox", "Omar", "Two"),
                mail("inbox", "Lina", "Three"),
            ],
            true,
        );

        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].title, "Inbox — 3 new messages");
        assert_eq!(toasts[0].body, "Sara Ali, Omar +1 more");
    }

    #[test]
    fn previews_off_keeps_names_and_subjects_out() {
        let toasts = plan_toasts(&[mail("inbox", "Sara Ali", "Secret plan")], false);

        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].title, "Inbox — new message");
        assert_eq!(toasts[0].body, "1 new message");
        assert!(!toasts[0].body.contains("Sara"));
        assert!(!toasts[0].body.contains("Secret"));

        let many = plan_toasts(
            &[
                mail("spam", "Winner", "Claim now"),
                mail("spam", "Bank", "Verify"),
            ],
            false,
        );
        assert_eq!(many[0].body, "2 new messages");
    }

    #[test]
    fn clipping_stays_on_character_boundaries() {
        let arabic = "مرحبا بالعالم ".repeat(20);
        let emoji = "🎉".repeat(100);

        let arabic_clipped = clip(&arabic, MAX_SUBJECT_CHARS);
        assert_eq!(arabic_clipped.chars().count(), MAX_SUBJECT_CHARS + 1);
        assert!(arabic.starts_with(arabic_clipped.trim_end_matches('…')));

        let emoji_clipped = clip(&emoji, MAX_SUBJECT_CHARS);
        assert_eq!(emoji_clipped.chars().count(), MAX_SUBJECT_CHARS + 1);
        assert_eq!(
            emoji_clipped.chars().filter(|c| *c == '🎉').count(),
            MAX_SUBJECT_CHARS
        );

        // Text shorter than the cap is unchanged.
        assert_eq!(clip("مرحبا", MAX_SUBJECT_CHARS), "مرحبا");
        assert_eq!(clip("hello", 5), "hello");
    }

    #[test]
    fn inbox_and_spam_get_one_toast_each() {
        let toasts = plan_toasts(
            &[
                mail("inbox", "Sara", "Hello"),
                mail("spam", "Winner", "Prize"),
                mail("spam", "Bank", "Verify"),
            ],
            true,
        );

        assert_eq!(toasts.len(), 2);
        assert!(toasts[0].title.starts_with("Inbox"));
        assert!(toasts[1].title.starts_with("Spam"));
    }

    #[test]
    fn folders_that_are_never_announced_are_ignored() {
        let toasts = plan_toasts(
            &[
                mail("sent", "Me", "Hello"),
                mail("archive", "Sara", "Old"),
                mail("trash", "Spam", "Gone"),
            ],
            true,
        );

        assert!(toasts.is_empty());
    }

    #[test]
    fn scope_decides_which_folder_is_announced() {
        assert!(scope_allows("inbox_spam", "inbox"));
        assert!(scope_allows("inbox_spam", "spam"));
        assert!(scope_allows("inbox", "inbox"));
        assert!(!scope_allows("inbox", "spam"));
        assert!(!scope_allows("spam", "inbox"));
        assert!(scope_allows("spam", "spam"));
        // An unknown value must not silence everything.
        assert!(scope_allows("anything", "inbox"));
        assert!(scope_allows("anything", "spam"));
    }
}
