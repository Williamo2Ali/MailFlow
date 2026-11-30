//! Periodic Inbox/Spam refresh while the app is open.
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

/// How often idle accounts are checked for new mail.
const INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Emitted after every round so the interface can refresh its cached rows.
pub const SYNCED_EVENT: &str = "mailflow://synced";

/// Starts the loop once, from `setup`.
///
/// A round is sequential on purpose: the per-account sync guard cannot protect
/// one account from two folders at once, and syncing several accounts in
/// parallel would only spend bandwidth without arriving sooner.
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

    let accounts = match database.real_accounts() {
        Ok(accounts) => accounts,
        Err(_) => return,
    };

    for account in accounts.iter().filter(|account| !account.needs_reconnect) {
        // Inbox drags Spam along, exactly like a folder query does. Both are
        // throttled per folder, and the shared guard defers to a running query.
        notify::sync_and_notify(app, &database, &session, account, "inbox", false).await;
        notify::sync_and_notify(app, &database, &session, account, "spam", false).await;
    }

    // Emitted even for an empty round: a message may have been read or deleted
    // on another device, and refreshing one cached query costs nothing.
    let _ = app.emit(SYNCED_EVENT, ());
}
