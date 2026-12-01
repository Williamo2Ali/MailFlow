//! Periodic Inbox/Spam refresh of the active account while the app is open.
//!
//! Windows toasts only matter when nobody is clicking, and mail reaches the
//! cache only through a sync, so this loop is what closes that gap. It is
//! optional: one round runs only while both `notify.desktop` and
//! `notify.background` are on, and it never shows a toast itself.

use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::db::Database;
use crate::notify;
use crate::session::Session;

/// How often the active account is checked for new mail.
const INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Emitted after every round so the interface can refresh its cached rows.
pub const SYNCED_EVENT: &str = "mailflow://synced";

/// Starts the loop once, from `setup`.
///
/// A round is sequential on purpose: the per-account sync guard cannot protect
/// one account from two folders at once, and only the account the interface is
/// showing is ever refreshed.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(INTERVAL);
        // `interval` fires immediately; skip that tick so starting the app is
        // never delayed by network work.
        ticker.tick().await;
        loop {
            ticker.tick().await;
            run_round(&app).await;
        }
    });
}

/// Whether a background round may touch this account: only the one the
/// interface is showing, and never one that needs to be reconnected.
fn is_target(account_id: &str, needs_reconnect: bool, active: Option<&str>) -> bool {
    !needs_reconnect && active == Some(account_id)
}

async fn run_round(app: &AppHandle) {
    let database = app.state::<Database>();
    let session = app.state::<Session>();

    let settings = match database.notification_settings() {
        Ok(settings) => settings,
        Err(_) => return,
    };
    // A background sync exists for its toasts: with desktop notifications off
    // there is no reason to talk to a provider on its own.
    if !settings.desktop || !settings.background {
        return;
    }

    // The interface reports the account it shows; nothing else is refreshed.
    let Some(active) = session.active_account() else {
        return;
    };

    let accounts = match database.real_accounts() {
        Ok(accounts) => accounts,
        Err(_) => return,
    };

    for account in accounts
        .iter()
        .filter(|account| is_target(&account.id, account.needs_reconnect, Some(&active)))
    {
        // Inbox drags Spam along, exactly like a folder query does. Both are
        // throttled per folder, and the shared guard defers to a running query.
        notify::sync_and_notify(app, &database, &session, account, "inbox", false).await;
        notify::sync_and_notify(app, &database, &session, account, "spam", false).await;
    }

    // Emitted even for an empty round: a message may have been read or deleted
    // on another device, and refreshing one cached query costs nothing.
    let _ = app.emit(SYNCED_EVENT, ());
}

#[cfg(test)]
mod tests {
    use super::is_target;

    #[test]
    fn the_active_account_is_a_target() {
        assert!(is_target("google_1", false, Some("google_1")));
    }

    #[test]
    fn another_account_is_not_a_target() {
        assert!(!is_target("google_2", false, Some("google_1")));
    }

    #[test]
    fn an_account_that_needs_reconnecting_is_never_a_target() {
        assert!(!is_target("google_1", true, Some("google_1")));
    }

    #[test]
    fn no_active_account_means_no_target() {
        assert!(!is_target("google_1", false, None));
    }
}
