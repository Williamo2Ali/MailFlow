use chrono::Utc;

use crate::db::{Database, StoredAccount};
use crate::error::AppError;
use crate::oauth;
use crate::providers::{self, mailbox, MailProvider, PageRequest};
use crate::session::Session;

/// How long a cached snapshot stays fresh before another sync is allowed.
const THROTTLE_SECONDS: i64 = 20;
/// How many inbox messages one page holds.
const PAGE_SIZE: u32 = 25;
/// How many blocked messages one sweep moves before the next refresh finishes.
const SWEEP_LIMIT: usize = 50;
/// How many provider requests a sweep keeps in flight.
const SWEEP_PARALLEL: usize = 4;

/// What one refresh learned, for the caller that decides about toasts.
///
/// `sync_inner` never shows anything: it reports the facts and the command
/// layer hands them to `notify`, so a failed toast can never fail a sync.
#[derive(Debug, Default)]
pub struct SyncReport {
    /// True when this (account, folder) had never been synced before.
    pub first_sync: bool,
    /// Unread messages on the newest page that was just fetched.
    pub unread: Vec<UnreadMail>,
}

/// One unread message from a refreshed page, with only what a toast needs.
#[derive(Debug, Clone)]
pub struct UnreadMail {
    pub provider_id: String,
    pub sender: String,
    pub subject: String,
}

/// Refreshes one folder of one account and replaces its newest cached slice.
///
/// A revoked or expired refresh token flips the account into the
/// "needs reconnect" state; any other failure is recorded so the interface can
/// explain why the folder did not update.
pub async fn sync_account(
    database: &Database,
    session: &Session,
    account: &StoredAccount,
    folder: &str,
    force: bool,
) -> Result<SyncReport, AppError> {
    // A provider this build cannot read is skipped, so its cache is left alone
    // instead of looking like an empty inbox.
    let Some(provider) = providers::for_kind(&account.kind) else {
        return Ok(SyncReport::default());
    };

    // Two queries often arrive together (the shell and the inbox); only the
    // first one talks to Google.
    if !session.begin_sync(&account.id) {
        return Ok(SyncReport::default());
    }

    let result = sync_inner(database, session, provider, account, folder, force).await;
    session.end_sync(&account.id);

    if let Err(error) = &result {
        if !matches!(error, AppError::ReconnectRequired) {
            database.mark_sync_error(&account.id, Some(&error.to_string()))?;
        }
    }

    result
}

async fn sync_inner(
    database: &Database,
    session: &Session,
    provider: &dyn MailProvider,
    account: &StoredAccount,
    folder: &str,
    force: bool,
) -> Result<SyncReport, AppError> {
    if !provider.folders().contains(&folder) {
        return Ok(SyncReport::default());
    }

    if !force {
        if let Some(last) = database.last_sync(&account.id, folder)? {
            if (Utc::now() - last).num_seconds() < THROTTLE_SECONDS {
                return Ok(SyncReport::default());
            }
        }
    }

    // Read before the rows are replaced: the first sync of a folder is the
    // silent baseline for it, independent of every other folder.
    let first_sync = database.last_sync(&account.id, folder)?.is_none();

    let token = access_token(database, session, account).await?;

    let page = match provider
        .fetch_folder(PageRequest {
            http: &session.http,
            access_token: &token,
            folder,
            limit: PAGE_SIZE,
            cursor: None,
            query: None,
        })
        .await
    {
        Ok(page) => page,
        Err(AppError::ReconnectRequired) => {
            session.forget(&account.id);
            database.mark_needs_reconnect(&account.id, true)?;
            return Err(AppError::ReconnectRequired);
        }
        Err(error) => return Err(error),
    };

    database.replace_folder(
        &account.id,
        folder,
        &page.messages,
        page.next_page_token.as_deref(),
    )?;
    database.mark_needs_reconnect(&account.id, false)?;
    database.mark_sync_error(&account.id, None)?;

    // New mail from a blocked sender is pulled out of Inbox at the provider.
    // Only Inbox holds what a sweep moves, and a failure here never fails the
    // refresh: the flag is local, so the next sweep finishes the job.
    if folder == "inbox" {
        let _ = sweep_blocked(database, session, account).await;
    }

    // The page is stored (and `blocked` recomputed) before this runs, so the
    // flag is the single answer for both the list and the toasts.
    let unread_ids: Vec<String> = page
        .messages
        .iter()
        .filter(|message| message.unread)
        .map(|message| format!("{}:{}", account.id, message.provider_id))
        .collect();
    let hidden = database.blocked_among(&account.id, &unread_ids)?;

    let unread = page
        .messages
        .iter()
        .filter(|message| message.unread)
        .filter(|message| !hidden.contains(&format!("{}:{}", account.id, message.provider_id)))
        .map(|message| UnreadMail {
            provider_id: message.provider_id.clone(),
            sender: message.sender.clone(),
            subject: message.subject.clone(),
        })
        .collect();

    Ok(SyncReport { first_sync, unread })
}

/// What one sweep managed to move out of Inbox.
#[derive(Debug, Default)]
pub struct SweepOutcome {
    /// Messages the provider accepted into Spam and the cache followed.
    pub moved: usize,
    /// Messages the provider or the cache refused; the next refresh retries.
    pub failed: usize,
    /// Messages still waiting, whether beyond this sweep's cap or failed.
    pub pending: usize,
}

/// Moves blocked Inbox mail to Spam at the provider. Never fails the caller.
///
/// `pending` counts what is still in the Inbox afterwards, so the toast can
/// say "30 more will move on the next refresh" instead of pretending the whole
/// pile is gone.
pub async fn sweep_blocked(
    database: &Database,
    session: &Session,
    account: &StoredAccount,
) -> SweepOutcome {
    use futures::stream::{self, StreamExt};

    let Ok(targets) = database.blocked_inbox_targets(&account.id) else {
        return SweepOutcome::default();
    };
    if targets.is_empty() {
        return SweepOutcome::default();
    }

    let Ok(token) = access_token(database, session, account).await else {
        return SweepOutcome {
            pending: targets.len(),
            ..Default::default()
        };
    };

    let http = &session.http;
    let kind = account.kind.as_str();
    let total = targets.len();
    let batch: Vec<(String, String)> = targets.into_iter().take(SWEEP_LIMIT).collect();

    let results = stream::iter(batch)
        .map(|(message_id, provider_id)| {
            let token = token.as_str();
            async move {
                mailbox::modify(http, token, kind, &provider_id, &["SPAM"], &["INBOX"])
                    .await
                    .map(|_| message_id)
            }
        })
        .buffer_unordered(SWEEP_PARALLEL)
        .collect::<Vec<_>>()
        .await;

    let mut outcome = SweepOutcome::default();
    for result in results {
        match result {
            Ok(message_id) if database.apply_action(&message_id, "spam").is_ok() => {
                outcome.moved += 1
            }
            _ => outcome.failed += 1,
        }
    }
    outcome.pending = total.saturating_sub(outcome.moved);

    outcome
}

/// Loads the next older page of one account's inbox.
///
/// Returns `false` when Gmail has no further pages, which is how the interface
/// knows to hide its "Load more" control.
pub async fn load_more(
    database: &Database,
    session: &Session,
    account: &StoredAccount,
    folder: &str,
) -> Result<bool, AppError> {
    let Some(provider) = providers::for_kind(&account.kind) else {
        return Ok(false);
    };

    if !provider.folders().contains(&folder) {
        return Ok(false);
    }

    // A running refresh owns the account; the next click will pick it up.
    if !session.begin_sync(&account.id) {
        return Ok(false);
    }

    let result = load_more_inner(database, session, provider, account, folder).await;
    session.end_sync(&account.id);

    if let Err(error) = &result {
        if !matches!(error, AppError::ReconnectRequired) {
            database.mark_sync_error(&account.id, Some(&error.to_string()))?;
        }
    }

    result
}

async fn load_more_inner(
    database: &Database,
    session: &Session,
    provider: &dyn MailProvider,
    account: &StoredAccount,
    folder: &str,
) -> Result<bool, AppError> {
    let Some(cursor) = database.folder_cursor(&account.id, folder)? else {
        return Ok(false);
    };

    let token = access_token(database, session, account).await?;

    let page = match provider
        .fetch_folder(PageRequest {
            http: &session.http,
            access_token: &token,
            folder,
            limit: PAGE_SIZE,
            cursor: Some(&cursor),
            query: None,
        })
        .await
    {
        Ok(page) => page,
        Err(AppError::ReconnectRequired) => {
            session.forget(&account.id);
            database.mark_needs_reconnect(&account.id, true)?;
            return Err(AppError::ReconnectRequired);
        }
        Err(error) => return Err(error),
    };

    database.append_folder(
        &account.id,
        folder,
        &page.messages,
        page.next_page_token.as_deref(),
    )?;
    database.mark_sync_error(&account.id, None)?;

    Ok(true)
}

/// Returns a usable access token, refreshing it when the memory copy expired.
pub(crate) async fn access_token(
    database: &Database,
    session: &Session,
    account: &StoredAccount,
) -> Result<String, AppError> {
    match session.access_token(&account.id) {
        Some(token) => Ok(token),
        None => refresh_token(database, session, account).await,
    }
}

async fn refresh_token(
    database: &Database,
    session: &Session,
    account: &StoredAccount,
) -> Result<String, AppError> {
    let stored = oauth::load_refresh_token(&account.id);

    let refresh_token = match stored {
        Ok(token) => token,
        Err(_) => {
            database.mark_needs_reconnect(&account.id, true)?;
            return Err(AppError::ReconnectRequired);
        }
    };

    let tokens = if account.kind == "microsoft" {
        // Microsoft has its own app registration and token endpoint.
        let microsoft = oauth::microsoft_config()?;
        oauth::microsoft_refresh(&session.http, &microsoft, &refresh_token).await
    } else {
        let google = oauth::client_config()?;
        oauth::refresh(&session.http, &google, &refresh_token).await
    };

    let tokens = match tokens {
        Ok(tokens) => tokens,
        Err(AppError::ReconnectRequired) => {
            database.mark_needs_reconnect(&account.id, true)?;
            return Err(AppError::ReconnectRequired);
        }
        Err(error) => return Err(error),
    };

    session.store(&account.id, &tokens.access_token, tokens.expires_in);
    Ok(tokens.access_token)
}
