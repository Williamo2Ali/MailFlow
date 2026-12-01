use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use tauri::{Manager, State};
use url::Url;

use crate::archive::{export, ArchiveState};
use crate::blocked;
use crate::db::Database;
use crate::error::AppError;
use crate::models::{
    Account, ArchiveDeleteResult, ArchiveExport, ArchiveJobStarted, ArchiveMark, ArchiveOptions,
    ArchiveRule, ArchiveStatus, ArchiveVerify, ArchivedMessage, ArchivedMessageDetail,
    AttachmentInfo, AttachmentPreview, BlockResult, BlockedSender, BrowserInfo, DraftDetails,
    DraftSaved, EmptyTrashResult, Label, Mail, NotificationSettings, OutgoingMail, SendReport,
    UnsubscribeResult,
};
use crate::notify;
use crate::oauth;
use crate::providers::{self, mailbox};
use crate::session::Session;
use crate::sync;

/// Returns every connected account, in the order it was added.
#[tauri::command]
pub fn list_accounts(database: State<'_, Database>) -> Result<Vec<Account>, AppError> {
    database.list_accounts()
}

/// The one account a query names, or `None` when it names none (or "all").
/// Anything that would touch the network must refuse to run without one.
fn single_account(account_id: Option<&str>) -> Option<&str> {
    account_id.filter(|id| !id.is_empty() && *id != "all")
}

/// Tells the native layer which account the interface is showing.
#[tauri::command]
pub fn set_active_account(
    session: State<'_, Session>,
    account_id: Option<String>,
) -> Result<(), AppError> {
    session.set_active_account(account_id);
    Ok(())
}

/// Cached rows only: no provider call, no sync. It lets the list paint at once
/// with whatever the last session stored, while a sync runs behind it.
#[tauri::command]
pub fn cached_messages(
    database: State<'_, Database>,
    account_id: Option<String>,
) -> Result<Vec<Mail>, AppError> {
    database.list_messages(single_account(account_id.as_deref()))
}

/// Returns message summaries, newest first.
///
/// `account_id` accepts a single account id; "all" or omitted means no account
/// was chosen, so the cached rows come back without a sync. `folder` selects
/// which folder is refreshed before the cached rows are returned; every folder
/// keeps its own cache and page cursor.
#[tauri::command]
pub async fn list_messages(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: Option<String>,
    folder: Option<String>,
    refresh: Option<bool>,
) -> Result<Vec<Mail>, AppError> {
    let Some(only) = single_account(account_id.as_deref()) else {
        // No single account was named: never sync everything at once.
        return database.list_messages(None);
    };
    let force = refresh.unwrap_or(false);
    let folder = normalize_folder(folder.as_deref());

    let accounts: Vec<_> = database
        .real_accounts()?
        .into_iter()
        .filter(|account| !account.needs_reconnect)
        .filter(|account| account.id == only)
        .collect();

    if !accounts.is_empty() && providers::is_supported_folder(&folder) {
        for account in &accounts {
            // One failing account must not hide the others, and a toast never
            // fails the sync: `notify` swallows its own errors.
            notify::sync_and_notify(&app, &database, &session, account, &folder, force).await;

            // Spam only syncs when its folder is opened, so Inbox drags it
            // along: both the bell and the toasts need its rows. Throttled per
            // folder like every other refresh.
            if folder == "inbox" {
                notify::sync_and_notify(&app, &database, &session, account, "spam", force).await;
            }
        }
    }

    database.list_messages(Some(only))
}

/// Loads the next older page of one folder for one account.
///
/// Returns the full cached list so the interface can swap it in without a
/// second round trip (and without triggering a refresh that resets pagination).
#[tauri::command]
pub async fn load_more_messages(
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: Option<String>,
    folder: Option<String>,
) -> Result<Vec<Mail>, AppError> {
    let Some(only) = single_account(account_id.as_deref()) else {
        // No single account was named: never page every account at once.
        return database.list_messages(None);
    };
    let folder = normalize_folder(folder.as_deref());

    let accounts: Vec<_> = database
        .real_accounts()?
        .into_iter()
        .filter(|account| !account.needs_reconnect)
        .filter(|account| account.id == only)
        .collect();

    if providers::is_supported_folder(&folder) {
        for account in &accounts {
            // One failing account must not hide the others.
            let _ = sync::load_more(&database, &session, account, &folder).await;
        }
    }

    database.list_messages(Some(only))
}

/// Whether any visible account still has older messages in this folder.
#[tauri::command]
pub fn has_more_messages(
    database: State<'_, Database>,
    account_id: Option<String>,
    folder: Option<String>,
) -> Result<bool, AppError> {
    let filter = account_id
        .as_deref()
        .filter(|value| *value != "all")
        .map(str::to_string);
    let folder = normalize_folder(folder.as_deref());

    database.has_more_messages(filter.as_deref(), &folder)
}

/// Maps a UI folder label ("Sent", "Spam") to its Gmail folder key.
fn normalize_folder(folder: Option<&str>) -> String {
    match folder
        .unwrap_or("inbox")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "inbox" => "inbox".into(),
        "starred" => "starred".into(),
        "important" => "important".into(),
        "sent" => "sent".into(),
        "drafts" => "drafts".into(),
        "archive" => "archive".into(),
        "spam" => "spam".into(),
        "trash" => "trash".into(),
        other => other.into(),
    }
}

/// Applies one action to every selected message.
///
/// Gmail is changed first and the cache second, so a failed request leaves the
/// interface showing the truth instead of an optimistic lie. `trash` uses
/// Gmail's own trash (recoverable), never a permanent delete.
#[tauri::command]
pub async fn message_action(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message_ids: Vec<String>,
    action: String,
) -> Result<(), AppError> {
    let action = action.trim().to_ascii_lowercase();

    let (add, remove, trash) = match action.as_str() {
        "star" => (vec!["STARRED"], vec![], false),
        "unstar" => (vec![], vec!["STARRED"], false),
        "important" => (vec!["IMPORTANT"], vec![], false),
        "unimportant" => (vec![], vec!["IMPORTANT"], false),
        "read" => (vec![], vec!["UNREAD"], false),
        "unread" => (vec!["UNREAD"], vec![], false),
        "archive" => (vec![], vec!["INBOX"], false),
        "spam" => (vec!["SPAM"], vec!["INBOX"], false),
        "trash" => (vec![], vec![], true),
        other => {
            return Err(AppError::InvalidData(format!(
                "unknown message action: {other}"
            )))
        }
    };

    // One token per account, no matter how many messages are selected.
    let mut by_account: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for id in &message_ids {
        let Some((account_id, provider_id)) = database.message_target(id)? else {
            continue;
        };
        by_account
            .entry(account_id)
            .or_default()
            .push((id.clone(), provider_id));
    }

    for (account_id, targets) in by_account {
        let Some(account) = database.stored_account(&account_id)? else {
            continue;
        };
        let token = sync::access_token(&database, &session, &account).await?;

        for (message_id, provider_id) in targets {
            if trash {
                mailbox::trash(&session.http, &token, &account.kind, &provider_id).await?;
            } else {
                mailbox::modify(
                    &session.http,
                    &token,
                    &account.kind,
                    &provider_id,
                    &add,
                    &remove,
                )
                .await?;
            }

            // Mirror the change locally as soon as Gmail accepts it.
            database.apply_action(&message_id, &action)?;
        }
    }

    Ok(())
}

/// Empties the provider's Trash folder for good.
///
/// The provider is asked first and the cache is cleared second, so a failed
/// request never hides mail that still exists. Sample accounts are refused
/// because `stored_account` only returns real ones.
#[tauri::command]
pub async fn empty_trash(
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: String,
) -> Result<EmptyTrashResult, AppError> {
    let Some(account) = database.stored_account(&account_id)? else {
        return Err(AppError::InvalidData(
            "This account cannot empty its trash.".into(),
        ));
    };
    let token = sync::access_token(&database, &session, &account).await?;
    let ids = mailbox::trash_message_ids(&session.http, &token, &account.kind).await?;

    if ids.is_empty() {
        database.clear_folder(&account_id, "trash")?;
        return Ok(EmptyTrashResult {
            deleted: 0,
            failed: 0,
        });
    }

    let (deleted, failed) =
        mailbox::delete_forever(&session.http, &token, &account.kind, &ids).await?;

    // The cache is dropped rather than patched row by row: the next sync then
    // rebuilds Trash from the provider, including anything that refused.
    database.clear_folder(&account_id, "trash")?;

    Ok(EmptyTrashResult { deleted, failed })
}

/// Deletes messages for good, only from the Trash folder.
///
/// Gmail and Graph keep a trashed message recoverable until this is asked for,
/// so any id that is not in `trash` right now is counted as failed and left
/// alone. Each message is removed individually so the cache matches the
/// provider exactly, even when one of them is already gone.
#[tauri::command]
pub async fn delete_messages_forever(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message_ids: Vec<String>,
) -> Result<EmptyTrashResult, AppError> {
    let mut deleted = 0u32;
    let mut failed = 0u32;
    // account id -> (provider kind, access token), fetched once per account.
    let mut accounts: HashMap<String, (String, String)> = HashMap::new();

    for message_id in &message_ids {
        let folder = database.message_folder(message_id)?;
        if folder.as_deref() != Some("trash") {
            failed += 1;
            continue;
        }

        let Some((account_id, provider_id)) = database.message_target(message_id)? else {
            failed += 1;
            continue;
        };

        if !accounts.contains_key(&account_id) {
            let Some(account) = database.stored_account(&account_id)? else {
                failed += 1;
                continue;
            };
            let token = sync::access_token(&database, &session, &account).await?;
            accounts.insert(account_id.clone(), (account.kind, token));
        }

        let Some((kind, token)) = accounts.get(&account_id) else {
            failed += 1;
            continue;
        };

        match mailbox::delete_message_forever(&session.http, token, kind, &provider_id).await {
            Ok(()) => {
                database.remove_message(message_id)?;
                deleted += 1;
            }
            Err(AppError::ReconnectRequired) => return Err(AppError::ReconnectRequired),
            Err(_) => failed += 1,
        }
    }

    Ok(EmptyTrashResult { deleted, failed })
}

/// Hides all mail from one sender and moves what is in Inbox to Spam.
///
/// The rule is local and is written first; the provider move is best effort.
/// A failed move never fails the request, because the rule is what hides the
/// mail and the next refresh retries the sweep.
#[tauri::command]
pub async fn block_sender(
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: String,
    address: String,
    block_address: bool,
    block_domain: bool,
) -> Result<BlockResult, AppError> {
    let Some(account) = database.stored_account(&account_id)? else {
        return Err(AppError::InvalidData(
            "This account cannot block senders.".into(),
        ));
    };
    if !block_address && !block_domain {
        return Err(AppError::InvalidData(
            "Choose the address, the domain, or both.".into(),
        ));
    }

    // A provider's `From` header can still carry a display name; the stored
    // rule holds only the address, exactly as the SQL matcher compares it.
    let address = blocked::normalize_address(&address)
        .ok_or_else(|| AppError::InvalidData("Enter an email address.".into()))?;
    let parsed = blocked::parse_address(&address).map_err(AppError::InvalidData)?;
    if let Some(stored) = database.account(&account_id)? {
        if stored.email.eq_ignore_ascii_case(&parsed) {
            return Err(AppError::InvalidData(
                "You cannot block your own address.".into(),
            ));
        }
    }

    let domain = blocked::domain_of(&parsed)
        .ok_or_else(|| {
            AppError::InvalidData("Enter an address like name@example.com.".into())
        })
        .and_then(|value| blocked::parse_domain(value).map_err(AppError::InvalidData))?;

    if block_domain && blocked::is_public_mail_domain(&domain) {
        return Err(AppError::InvalidData(format!(
            "{domain} is a public mailbox provider. Block the sender's address instead."
        )));
    }

    let before = database.blocked_total(&account_id)?;
    let now = Local::now().to_rfc3339();
    if block_address {
        database.add_blocked_sender(&account_id, "address", &parsed, &now)?;
    }
    if block_domain {
        database.add_blocked_sender(&account_id, "domain", &domain, &now)?;
    }
    let after = database.blocked_total(&account_id)?;

    let sweep = sync::sweep_blocked(&database, &session, &account).await;

    Ok(BlockResult {
        blocked: after.saturating_sub(before),
        moved: sweep.moved,
        failed: sweep.failed,
        pending: sweep.pending,
    })
}

/// Removes one local rule. Mail already in Spam stays there on purpose.
#[tauri::command]
pub fn unblock_sender(database: State<'_, Database>, id: String) -> Result<(), AppError> {
    database.remove_blocked_sender(&id)?;
    Ok(())
}

/// Lists the blocked senders of one account, or of every account.
#[tauri::command]
pub fn list_blocked_senders(
    database: State<'_, Database>,
    account_id: Option<String>,
) -> Result<Vec<BlockedSender>, AppError> {
    let filter = account_id.as_deref().filter(|value| *value != "all");
    database.list_blocked_senders(filter)
}

/// Lists the user labels of the chosen account, refreshing the cache first.
///
/// A network failure falls back to the cached labels: a label list that is a
/// little stale is better than a sidebar that empties itself. No account named
/// means the cache is returned untouched.
#[tauri::command]
pub async fn list_labels(
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: Option<String>,
) -> Result<Vec<Label>, AppError> {
    let Some(only) = single_account(account_id.as_deref()) else {
        // No single account was named: never refresh every account at once.
        return database.list_labels(None);
    };
    let accounts: Vec<_> = database
        .real_accounts()?
        .into_iter()
        .filter(|account| !account.needs_reconnect)
        .filter(|account| account.id == only)
        .collect();

    for account in &accounts {
        let Ok(token) = sync::access_token(&database, &session, account).await else {
            continue;
        };
        if let Ok(labels) = mailbox::list_labels(&session.http, &token, &account.kind).await {
            let _ = database.replace_labels(&account.id, &labels);
        }
    }

    database.list_labels(Some(only))
}

/// Creates a Gmail label and returns it for the sidebar.
#[tauri::command]
pub async fn create_label(
    database: State<'_, Database>,
    session: State<'_, Session>,
    account_id: String,
    name: String,
) -> Result<Label, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::InvalidData("A label needs a name.".into()));
    }

    let account = database
        .stored_account(&account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
    let token = sync::access_token(&database, &session, &account).await?;
    let remote = mailbox::create_label(&session.http, &token, &account.kind, name).await?;

    database.upsert_label(&account_id, &remote)
}

/// Renames a label. MailFlow never deletes labels, so Gmail stays intact.
#[tauri::command]
pub async fn rename_label(
    database: State<'_, Database>,
    session: State<'_, Session>,
    label_id: String,
    name: String,
) -> Result<(), AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::InvalidData("A label needs a name.".into()));
    }

    let (account_id, provider_id) = split_id(&label_id)?;
    let account = database
        .stored_account(&account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
    let token = sync::access_token(&database, &session, &account).await?;

    mailbox::rename_label(&session.http, &token, &account.kind, &provider_id, name).await?;
    database.rename_label(&label_id, name)
}

/// Adds or removes one label on a set of messages.
#[tauri::command]
pub async fn set_message_label(
    database: State<'_, Database>,
    session: State<'_, Session>,
    label_id: String,
    message_ids: Vec<String>,
    add: bool,
) -> Result<(), AppError> {
    let (account_id, provider_id) = split_id(&label_id)?;
    let account = database
        .stored_account(&account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
    let token = sync::access_token(&database, &session, &account).await?;

    for message_id in &message_ids {
        let Some((owner, provider_message)) = database.message_target(message_id)? else {
            continue;
        };
        if owner != account_id {
            continue;
        }

        if add {
            mailbox::modify(
                &session.http,
                &token,
                &account.kind,
                &provider_message,
                &[provider_id.as_str()],
                &[],
            )
            .await?;
        } else {
            mailbox::modify(
                &session.http,
                &token,
                &account.kind,
                &provider_message,
                &[],
                &[provider_id.as_str()],
            )
            .await?;
        }

        let mut labels = database.message_labels(message_id)?.unwrap_or_default();
        if add {
            if !labels.contains(&provider_id) {
                labels.push(provider_id.clone());
            }
        } else {
            labels.retain(|id| id != &provider_id);
        }
        database.set_message_labels(message_id, &labels)?;
    }

    Ok(())
}

/// Sends one message from one connected account.
///
/// The whole MIME message is built in Rust, so a recipient, a subject, a
/// body, or a filename can never inject an extra header. Gmail keeps its own
/// copy in Sent. When the composer was editing a draft, the draft is updated
/// with the latest content and sent, which also removes it from Drafts.
#[tauri::command]
pub async fn send_message(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message: OutgoingMail,
) -> Result<SendReport, AppError> {
    let to = recipient_list("To", &message.to, true)?;
    let cc = recipient_list("Cc", &message.cc, false)?;
    let bcc = recipient_list("Bcc", &message.bcc, false)?;
    let subject = one_line(&message.subject);
    let body = message.body;
    let context = outgoing_context(&database, &message.account_id)?;
    let attachments = read_attachments(&message.attachments)?;

    // The report is written before the request, so an interrupted send is still
    // visible instead of vanishing without an explanation.
    let report_id = database.begin_send(&context.account.id, &to, &cc, &bcc, &subject)?;

    let token = match sync::access_token(&database, &session, &context.account).await {
        Ok(token) => token,
        Err(error) => {
            database.fail_send(&report_id, &error.to_string())?;
            return Err(error);
        }
    };

    let outgoing = providers::OutgoingMessage {
        from_name: &context.name,
        from_email: &context.email,
        to: &to,
        cc: &cc,
        bcc: &bcc,
        subject: &subject,
        body: &body,
        html: message.html.as_deref(),
        attachments: &attachments,
    };

    let receipt = match message.draft_message_id.as_deref() {
        Some(draft_message_id) => {
            let draft_id = match resolve_draft(
                &database,
                &session.http,
                &token,
                &context.account.kind,
                draft_message_id,
            )
            .await
            {
                Ok(draft_id) => draft_id,
                Err(error) => {
                    database.fail_send(&report_id, &error.to_string())?;
                    return Err(error);
                }
            };

            if let Err(error) = mailbox::update_draft(
                &session.http,
                &token,
                &context.account.kind,
                &draft_id,
                &outgoing,
            )
            .await
            {
                database.fail_send(&report_id, &error.to_string())?;
                return Err(error);
            }

            let receipt = match mailbox::send_draft(
                &session.http,
                &token,
                &context.account.kind,
                &draft_id,
            )
            .await
            {
                Ok(receipt) => receipt,
                Err(error) => {
                    database.fail_send(&report_id, &error.to_string())?;
                    return Err(error);
                }
            };

            database.delete_draft_meta(draft_message_id)?;
            receipt
        }
        None => match mailbox::send_message(&session.http, &token, &context.account.kind, &outgoing)
            .await
        {
            Ok(receipt) => receipt,
            Err(error) => {
                database.fail_send(&report_id, &error.to_string())?;
                return Err(error);
            }
        },
    };

    // A bounce refers to the `Message-ID` Gmail assigned, so it is read from the
    // copy in Sent right after the send. Graph has no equivalent id to read.
    let rfc_message_id = match receipt.provider_id.as_deref() {
        Some(provider_id) if context.account.kind == "google" => {
            providers::google::rfc_message_id(&session.http, &token, provider_id)
                .await
                .unwrap_or_default()
        }
        _ => String::new(),
    };

    database.finish_send(
        &report_id,
        &context.account.id,
        receipt.provider_id.as_deref(),
        receipt.thread_id.as_deref(),
        &rfc_message_id,
    )?;

    database
        .send_report(&report_id)?
        .ok_or_else(|| AppError::InvalidData("the send report could not be stored".into()))
}

/// Lists the send reports for one account, or every account when omitted.
#[tauri::command]
pub fn list_send_reports(
    database: State<'_, Database>,
    account_id: Option<String>,
) -> Result<Vec<SendReport>, AppError> {
    let filter = account_id.as_deref().filter(|value| *value != "all");
    database.list_send_reports(filter)
}

/// Saves the composer's content as a Gmail draft.
///
/// A new draft gets a Gmail draft id; editing one keeps the same draft so the
/// Drafts folder never fills with copies. The recipients are stored locally
/// because Gmail's message id is not enough to reopen the composer.
#[tauri::command]
pub async fn save_draft(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message: OutgoingMail,
) -> Result<DraftSaved, AppError> {
    let to = recipient_list("To", &message.to, false)?;
    let cc = recipient_list("Cc", &message.cc, false)?;
    let bcc = recipient_list("Bcc", &message.bcc, false)?;
    let subject = one_line(&message.subject);
    let body = message.body;
    let context = outgoing_context(&database, &message.account_id)?;
    let attachments = read_attachments(&message.attachments)?;

    let token = sync::access_token(&database, &session, &context.account).await?;

    let outgoing = providers::OutgoingMessage {
        from_name: &context.name,
        from_email: &context.email,
        to: &to,
        cc: &cc,
        bcc: &bcc,
        subject: &subject,
        body: &body,
        html: message.html.as_deref(),
        attachments: &attachments,
    };

    let draft = match message.draft_message_id.as_deref() {
        Some(existing) => {
            let draft_id = resolve_draft(
                &database,
                &session.http,
                &token,
                &context.account.kind,
                existing,
            )
            .await?;
            mailbox::update_draft(
                &session.http,
                &token,
                &context.account.kind,
                &draft_id,
                &outgoing,
            )
            .await?;
            providers::DraftRef {
                draft_id,
                message_id: split_id(existing)?.1,
            }
        }
        None => {
            mailbox::create_draft(&session.http, &token, &context.account.kind, &outgoing).await?
        }
    };

    if draft.message_id.is_empty() {
        return Err(AppError::State(
            "Gmail did not return the saved draft.".into(),
        ));
    }

    let message_id = format!("{}:{}", context.account.id, draft.message_id);
    database.save_draft_meta(&message_id, &draft.draft_id, &to, &cc, &bcc)?;

    // Make the draft visible in the sidebar right away instead of after the
    // next scheduled sync.
    let _ = sync::sync_account(&database, &session, &context.account, "drafts", true).await;

    Ok(DraftSaved {
        message_id,
        draft_id: draft.draft_id,
    })
}

/// Returns what the composer needs to reopen a draft.
///
/// The provider is asked for the content, because the editor must reopen with
/// the draft's rich text rather than flattening it to plain text. MailFlow's
/// stored draft id keeps that to one request. The local mapping answers only
/// when the provider cannot: a draft still opens offline, with the cached row
/// supplying the body.
#[tauri::command]
pub async fn draft_details(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message_id: String,
) -> Result<DraftDetails, AppError> {
    let local = database.draft_meta(&message_id)?;
    let (account_id, provider_id) = split_id(&message_id)?;
    let Some(account) = database.stored_account(&account_id)? else {
        return Ok(local_details(local));
    };
    if account.needs_reconnect {
        return Ok(local_details(local));
    }
    let Ok(token) = sync::access_token(&database, &session, &account).await else {
        return Ok(local_details(local));
    };

    // A known draft id skips the draft-list search, so reopening still works
    // when an account holds more drafts than that list page returns.
    let remote = match local
        .as_ref()
        .map(|meta| meta.draft_id.as_str())
        .filter(|draft_id| !draft_id.is_empty())
    {
        Some(draft_id) => {
            mailbox::draft_by_id(&session.http, &token, &account.kind, draft_id)
                .await
                .map(Some)
        }
        None => mailbox::draft_details(&session.http, &token, &account.kind, &provider_id).await,
    };

    // A failed request falls back to the local mapping: reopening a draft must
    // not depend on the network when MailFlow already knows the recipients.
    let Ok(Some(headers)) = remote else {
        return Ok(local_details(local));
    };

    let draft_id = if headers.draft_id.is_empty() {
        local
            .as_ref()
            .map(|meta| meta.draft_id.clone())
            .unwrap_or_default()
    } else {
        headers.draft_id
    };
    let pick = |remote: &str, local: &Option<String>| {
        if !remote.trim().is_empty() {
            remote.to_string()
        } else {
            local.clone().unwrap_or_default()
        }
    };
    let to = pick(&headers.to, &local.as_ref().map(|meta| meta.to.clone()));
    let cc = pick(&headers.cc, &local.as_ref().map(|meta| meta.cc.clone()));
    let bcc = pick(&headers.bcc, &local.as_ref().map(|meta| meta.bcc.clone()));

    if !draft_id.is_empty() {
        database.save_draft_meta(&message_id, &draft_id, &to, &cc, &bcc)?;
    }

    Ok(DraftDetails {
        draft_id,
        to,
        cc,
        bcc,
        body: headers.body,
        body_html: headers.body_html,
    })
}

/// The composer's answer when the provider cannot be asked.
fn local_details(meta: Option<crate::db::DraftMeta>) -> DraftDetails {
    match meta {
        Some(meta) => DraftDetails {
            draft_id: meta.draft_id,
            to: meta.to,
            cc: meta.cc,
            bcc: meta.bcc,
            body: String::new(),
            body_html: String::new(),
        },
        None => DraftDetails {
            draft_id: String::new(),
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            body: String::new(),
            body_html: String::new(),
        },
    }
}

/// Opens the native file picker and returns the chosen files.
///
/// Only paths cross the boundary; the bytes are read in Rust at send time.
#[tauri::command]
pub async fn pick_attachments() -> Result<Vec<AttachmentInfo>, AppError> {
    let files = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Attach files")
            .pick_files()
    })
    .await
    .map_err(|_| AppError::State("The file picker closed unexpectedly.".into()))?
    .unwrap_or_default();

    Ok(files
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("attachment")
                .to_string();
            let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            AttachmentInfo {
                name,
                path: path.display().to_string(),
                size,
            }
        })
        .collect())
}

/// The From identity and stored account behind an outgoing message.
struct OutgoingContext {
    account: crate::db::StoredAccount,
    name: String,
    email: String,
}

fn outgoing_context(database: &Database, account_id: &str) -> Result<OutgoingContext, AppError> {
    let account = database
        .stored_account(account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
    if account.needs_reconnect {
        return Err(AppError::ReconnectRequired);
    }

    // The From header needs the address and display name, which live on the
    // account row rather than on the token record.
    let identity = database
        .list_accounts()?
        .into_iter()
        .find(|candidate| candidate.id == account.id)
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;

    Ok(OutgoingContext {
        account,
        name: identity.name,
        email: identity.email,
    })
}

async fn resolve_draft(
    database: &Database,
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message_id: &str,
) -> Result<String, AppError> {
    if let Some(meta) = database.draft_meta(message_id)? {
        return Ok(meta.draft_id);
    }

    let (_, provider_id) = split_id(message_id)?;
    mailbox::find_draft(http, token, kind, &provider_id)
        .await?
        .ok_or_else(|| AppError::InvalidData("That draft is no longer in the mailbox.".into()))
}

/// Reads the chosen files, refusing anything that would exceed Gmail's limit.
fn read_attachments(paths: &[String]) -> Result<Vec<providers::OutgoingAttachment>, AppError> {
    // Gmail's ceiling is 25 MB for the encoded message, and base64 adds about a
    // third, so the raw files must stay well below it.
    const LIMIT: u64 = 18 * 1024 * 1024;
    let mut total = 0u64;
    let mut attachments = Vec::with_capacity(paths.len());

    for path in paths {
        let metadata = std::fs::metadata(path)
            .map_err(|_| AppError::InvalidData(format!("Could not open \"{path}\".")))?;
        total += metadata.len();
        if total > LIMIT {
            return Err(AppError::InvalidData(
                "Attachments are limited to 18 MB in total.".into(),
            ));
        }

        let bytes = std::fs::read(path)
            .map_err(|_| AppError::InvalidData(format!("Could not read \"{path}\".")))?;
        let name = std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attachment")
            .replace(['"', '\\', '\r', '\n'], "_");
        let mime_type = mime_for(&name).to_string();

        attachments.push(providers::OutgoingAttachment {
            name,
            mime_type,
            bytes,
        });
    }

    Ok(attachments)
}

/// A conservative MIME type from the file extension.
fn mime_for(name: &str) -> &'static str {
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// Collapses a header value to one line so nothing can add a header of its own.
fn one_line(value: &str) -> String {
    value
        .replace(['\r', '\n'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cleans one recipient field and rejects addresses that cannot be sent to.
///
/// `required` is true for To; Cc and Bcc may stay empty.
fn recipient_list(field: &str, value: &str, required: bool) -> Result<String, AppError> {
    let cleaned = value.replace(['\r', '\n'], " ");
    let addresses: Vec<&str> = cleaned
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();

    if addresses.is_empty() {
        return if required {
            Err(AppError::InvalidData(format!(
                "Add at least one {field} recipient before sending."
            )))
        } else {
            Ok(String::new())
        };
    }

    for address in &addresses {
        let parts: Vec<&str> = address.split('@').collect();
        let valid = parts.len() == 2
            && !parts[0].is_empty()
            && !parts[1].is_empty()
            && !address.chars().any(char::is_whitespace);
        if !valid {
            return Err(AppError::InvalidData(format!(
                "\"{address}\" is not a valid email address."
            )));
        }
    }

    Ok(addresses.join(", "))
}

/// Splits a stored `account:provider` id.
fn split_id(value: &str) -> Result<(String, String), AppError> {
    value
        .split_once(':')
        .map(|(account, provider)| (account.to_string(), provider.to_string()))
        .ok_or_else(|| AppError::InvalidData("That identifier is malformed.".into()))
}

/// Fetches one cached attachment from its provider.
///
/// Returns the stored file name and the bytes. Shared by Save-As and Preview.
async fn fetch_attachment_bytes(
    database: &Database,
    session: &Session,
    message_id: &str,
    attachment_id: &str,
) -> Result<(String, Vec<u8>), AppError> {
    let (account_id, provider_message) = split_id(message_id)?;

    // Checking the stored row means the webview cannot ask the provider for an
    // arbitrary id it made up.
    let stored = database
        .attachment(message_id, attachment_id)?
        .ok_or_else(|| AppError::InvalidData("That attachment is no longer cached.".into()))?;
    let account = database
        .stored_account(&account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
    let token = sync::access_token(database, session, &account).await?;

    let bytes = mailbox::download_attachment(
        &session.http,
        &token,
        &account.kind,
        &provider_message,
        attachment_id,
    )
    .await?;

    Ok((stored.filename, bytes))
}

/// Builds a preview on the blocking pool: parsing never holds the async runtime.
async fn render_preview(
    filename: String,
    bytes: Vec<u8>,
) -> Result<AttachmentPreview, AppError> {
    tauri::async_runtime::spawn_blocking(move || crate::preview::render(&filename, &bytes))
        .await
        .map_err(|_| AppError::State("The preview stopped unexpectedly.".into()))?
}

/// Builds a preview of one attachment of a cached message.
///
/// Only sanitized HTML leaves Rust; the webview never sees the bytes or a path.
#[tauri::command]
pub async fn preview_attachment(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message_id: String,
    attachment_id: String,
) -> Result<AttachmentPreview, AppError> {
    let (filename, bytes) =
        fetch_attachment_bytes(&database, &session, &message_id, &attachment_id).await?;
    render_preview(filename, bytes).await
}

/// Fetches one attachment and saves it where the person chooses.
///
/// Only paths cross the boundary: the bytes are downloaded in Rust and written
/// straight to the chosen file, so nothing untrusted reaches the webview.
#[tauri::command]
pub async fn download_attachment(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    session: State<'_, Session>,
    message_id: String,
    attachment_id: String,
) -> Result<Option<String>, AppError> {
    let (stored_filename, bytes) =
        fetch_attachment_bytes(&database, &session, &message_id, &attachment_id).await?;

    let directory = app.path().download_dir().ok();
    let suggested = safe_file_name(&stored_filename);
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save attachment")
            .set_file_name(&suggested);
        if let Some(directory) = directory {
            dialog = dialog.set_directory(directory);
        }
        dialog.save_file()
    })
    .await
    .map_err(|_| AppError::State("The save dialog closed unexpectedly.".into()))?;

    let Some(path) = chosen else {
        return Ok(None);
    };

    std::fs::write(&path, bytes)
        .map_err(|error| AppError::State(format!("Could not save the attachment: {error}")))?;

    Ok(Some(path.display().to_string()))
}

/// Opens a link found in a message in the chosen browser, or the system default.
///
/// Only web links are accepted: a stored body must never be able to make the
/// app launch another scheme or a local file. `browser_path` comes from the
/// link settings; when it is missing or stale the system default is used.
#[tauri::command]
pub fn open_message_link(url: String, browser_path: Option<String>) -> Result<(), AppError> {
    let parsed = Url::parse(url.trim())
        .map_err(|_| AppError::InvalidData("That link is not valid.".into()))?;

    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(AppError::InvalidData(
            "Only web links can be opened.".into(),
        ));
    }

    open_in_browser(parsed.as_str(), browser_path.as_deref())
}

/// Unsubscribes from a message the way the sender advertised.
///
/// A `one-click` target (RFC 8058) is POSTed in Rust; a `browser` target opens
/// the sender's page; a `mailto` target is handed back so the composer can send
/// it from the person's own account.
#[tauri::command]
pub async fn unsubscribe_message(
    database: State<'_, Database>,
    message_id: String,
) -> Result<UnsubscribeResult, AppError> {
    let unsubscribe = database.unsubscribe(&message_id)?.ok_or_else(|| {
        AppError::InvalidData("This message does not offer an unsubscribe link.".into())
    })?;

    if unsubscribe.method == "mailto" {
        return Ok(UnsubscribeResult {
            method: "mailto".into(),
            mailto: Some(unsubscribe.target),
        });
    }

    if unsubscribe.method == "one-click" {
        let posted = reqwest::Client::new()
            .post(&unsubscribe.target)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body("List-Unsubscribe=One-Click")
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map(|response| response.status().is_success())
            .unwrap_or(false);

        if posted {
            return Ok(UnsubscribeResult {
                method: "one-click".into(),
                mailto: None,
            });
        }
    }

    // A failed one-click request, or a plain page, both end in the browser.
    open::that(&unsubscribe.target)
        .map_err(|_| AppError::State("Could not open the unsubscribe page.".into()))?;

    Ok(UnsubscribeResult {
        method: "browser".into(),
        mailto: None,
    })
}

/// Writes one message to a plain-text file in the user's Downloads folder.
///
/// Returns the full path so the interface can show where the file went. Bodies
/// are stored as plain text already, so nothing from the provider is rendered.
#[tauri::command]
pub fn save_message_text(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    account_id: String,
    message_id: String,
) -> Result<String, AppError> {
    let message = database.export_message(&account_id, &message_id)?;
    let body = message
        .body
        .filter(|text| !text.trim().is_empty())
        .unwrap_or(message.preview);

    let text = format!(
        "Subject: {}\nFrom: {} <{}>\nDate: {}\n\n{}\n",
        message.subject, message.sender, message.address, message.received_at, body
    );

    let directory = app
        .path()
        .download_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|_| AppError::State("Could not find a folder to save into.".into()))?;
    let _ = std::fs::create_dir_all(&directory);

    let path = unique_path(&directory, &safe_file_name(&message.subject));
    std::fs::write(&path, text)
        .map_err(|error| AppError::State(format!("Could not write the file: {error}")))?;

    Ok(path.display().to_string())
}

/// Turns a subject into a filename Windows accepts.
fn safe_file_name(subject: &str) -> String {
    let cleaned: String = subject
        .chars()
        .map(|character| {
            if character.is_control() || "<>:\"/\\|?*".contains(character) {
                ' '
            } else {
                character
            }
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let shortened: String = collapsed.chars().take(80).collect();
    let trimmed = shortened.trim_matches(['.', ' ']).to_string();

    if trimmed.is_empty() {
        "message".into()
    } else {
        trimmed
    }
}

/// Avoids overwriting an earlier export with the same subject.
fn unique_path(directory: &std::path::Path, stem: &str) -> std::path::PathBuf {
    let mut candidate = directory.join(format!("{stem}.txt"));
    let mut counter = 2;

    while candidate.exists() {
        candidate = directory.join(format!("{stem} ({counter}).txt"));
        counter += 1;
    }

    candidate
}

/// Where each Windows browser keeps its executable, relative to an install root.
///
/// Three roots are enough in practice: the two Program Files trees and the
/// per-user LocalAppData tree. Anything installed elsewhere can still be
/// chosen through the "Other browser…" file picker.
const BROWSER_CANDIDATES: &[(&str, &[&str])] = &[
    (
        "Google Chrome",
        &[
            r"Google\Chrome\Application\chrome.exe",
            r"Google\Chrome Beta\Application\chrome.exe",
        ],
    ),
    (
        "Microsoft Edge",
        &[r"Microsoft\Edge\Application\msedge.exe"],
    ),
    ("Mozilla Firefox", &[r"Mozilla Firefox\firefox.exe"]),
    (
        "Opera",
        &[
            r"Programs\Opera\opera.exe",
            r"Opera\opera.exe",
            r"Programs\Opera GX\opera.exe",
            r"Programs\Opera GX\launcher.exe",
        ],
    ),
    (
        "Brave",
        &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
    ),
    ("Vivaldi", &[r"Vivaldi\Application\vivaldi.exe"]),
    (
        "UC Browser",
        &[
            r"UCBrowser\Application\UCBrowser.exe",
            r"UCBrowser\UCBrowser.exe",
        ],
    ),
];

/// Browsers installed on this machine, in a stable, familiar order.
fn installed_browsers() -> Vec<BrowserInfo> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
        .collect();

    let mut seen = Vec::new();
    let mut browsers = Vec::new();

    for (name, candidates) in BROWSER_CANDIDATES {
        for relative in *candidates {
            let Some(path) = roots
                .iter()
                .map(|root| root.join(relative))
                .find(|path| path.is_file())
            else {
                continue;
            };

            let key = path.to_string_lossy().to_lowercase();
            if !seen.contains(&key) {
                seen.push(key);
                browsers.push(BrowserInfo {
                    name: (*name).to_string(),
                    path: path.display().to_string(),
                });
            }
            break;
        }
    }

    browsers
}

/// The browsers offered in the add-account dialog.
#[tauri::command]
pub fn list_browsers() -> Vec<BrowserInfo> {
    installed_browsers()
}

/// Lets the person point at a browser installed outside the usual folders.
#[tauri::command]
pub async fn pick_browser() -> Result<Option<String>, AppError> {
    let path = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choose a browser")
            .add_filter("Programs", &["exe"])
            .pick_file()
    })
    .await
    .map_err(|_| AppError::State("The file picker closed unexpectedly.".into()))?;

    Ok(path.map(|path| path.display().to_string()))
}

/// Opens the sign-in page in the chosen browser, or the system default.
fn open_in_browser(url: &str, browser_path: Option<&str>) -> Result<(), AppError> {
    let Some(path) = browser_path.map(str::trim).filter(|path| !path.is_empty()) else {
        return open::that(url).map_err(|_| AppError::State("Could not open the browser.".into()));
    };

    // A saved browser can be uninstalled or moved. A stale setting must never
    // block a link, so fall back to whatever the system default is.
    if !std::path::Path::new(path).is_file() {
        return open::that(url).map_err(|_| AppError::State("Could not open the link.".into()));
    }

    // A browser already running simply opens a new window in its own profile,
    // which is exactly what carries the Google session we want to reach.
    std::process::Command::new(path)
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|_| {
            AppError::State("Could not open the selected browser. Choose another one.".into())
        })
}

/// Starts a provider's loopback OAuth flow and stores the new account.
///
/// `browser_path` picks which browser opens the sign-in page. Several accounts
/// often live in different browsers on one machine, and the default browser is
/// already signed in to one of them, so the choice cannot be left implicit.
/// `email_hint` pre-selects the account in the provider's chooser.
#[tauri::command]
pub async fn add_account(
    database: State<'_, Database>,
    session: State<'_, Session>,
    flow: State<'_, oauth::OAuthFlow>,
    kind: String,
    browser_path: Option<String>,
    email_hint: Option<String>,
) -> Result<Account, AppError> {
    let kind = kind.trim().to_ascii_lowercase();
    if kind != "google" && kind != "microsoft" {
        return Err(AppError::InvalidData(format!(
            "Unknown account type: {kind}"
        )));
    }

    // One flow at a time: starting again stops whatever was still waiting, so a
    // browser tab from a previous attempt cannot outlive its listener.
    let cancel = flow.begin();
    let _guard = FlowGuard {
        flow: flow.inner(),
        flag: Arc::clone(&cancel),
    };

    let loopback = oauth::Loopback::bind()?;
    let pkce = oauth::pkce();
    let state = oauth::random_state();

    // Microsoft requires a desktop redirect registered as http://localhost and
    // ignores the port; Google wants the literal loopback address.
    let redirect_uri = if kind == "microsoft" {
        format!("http://localhost:{}", loopback.port)
    } else {
        format!("http://127.0.0.1:{}", loopback.port)
    };

    let url = if kind == "microsoft" {
        let config = oauth::microsoft_config()?;
        oauth::microsoft_authorize_url(&config, &redirect_uri, &state, &pkce, email_hint.as_deref())
    } else {
        let config = oauth::client_config()?;
        oauth::authorize_url(&config, &redirect_uri, &state, &pkce, email_hint.as_deref())
    };
    open_in_browser(&url, browser_path.as_deref())?;

    let expected_state = state.clone();
    let waiting = Arc::clone(&cancel);
    let code = tauri::async_runtime::spawn_blocking(move || {
        // Ten minutes: a fresh Google account often needs a password, a phone
        // code, or a longer consent, and Cancel is now the way out.
        loopback.wait(&expected_state, Duration::from_secs(600), &waiting)
    })
    .await
    .map_err(|_| AppError::State("The sign-in window closed unexpectedly.".into()))??;

    let (account_id, email, name, tokens) = if kind == "microsoft" {
        let config = oauth::microsoft_config()?;
        let tokens = oauth::microsoft_exchange_code(
            &session.http,
            &config,
            &code,
            &redirect_uri,
            &pkce.verifier,
        )
        .await?;

        refuse_missing_microsoft_scopes(tokens.scope.as_deref())?;

        let refresh_token = tokens.refresh_token.clone().ok_or_else(|| {
            AppError::OAuth(
                "Microsoft did not return a refresh token. Remove MailFlow from your Microsoft account and try again."
                    .into(),
            )
        })?;

        // Graph is the authority on which mailbox signed in; the ID token is
        // optional for personal accounts.
        let profile = oauth::microsoft_profile(&session.http, &tokens.access_token).await?;
        let email = profile
            .email()
            .ok_or_else(|| AppError::OAuth("Microsoft did not share the account email.".into()))?;
        let name = profile
            .display_name
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| pretty_name(&email));

        (
            format!("microsoft_{}", profile.id),
            email,
            name,
            (tokens, refresh_token),
        )
    } else {
        let config = oauth::client_config()?;
        let tokens =
            oauth::exchange_code(&session.http, &config, &code, &redirect_uri, &pkce.verifier)
                .await?;

        // A person can uncheck individual permissions on the consent screen;
        // the flow then "succeeds" with a token that cannot read a message.
        let missing = oauth::missing_scopes(tokens.scope.as_deref());
        if !missing.is_empty() {
            return Err(AppError::OAuth(
                "Google did not grant Gmail access. Connect again and keep every permission checked."
                    .into(),
            ));
        }

        let refresh_token = tokens.refresh_token.clone().ok_or_else(|| {
            AppError::OAuth(
                "Google did not return a refresh token. Remove MailFlow from your Google account and try again."
                    .into(),
            )
        })?;

        let id_token = tokens
            .id_token
            .as_deref()
            .ok_or_else(|| AppError::OAuth("Google did not return an identity token.".into()))?;
        let claims = oauth::claims(id_token)?;
        let email = claims
            .email
            .ok_or_else(|| AppError::OAuth("Google did not share the account email.".into()))?;
        let name = claims.name.unwrap_or_else(|| pretty_name(&email));

        (
            format!("google_{}", claims.sub),
            email,
            name,
            (tokens, refresh_token),
        )
    };

    let (tokens, refresh_token) = tokens;
    oauth::save_refresh_token(&account_id, &refresh_token)?;
    let account = database.upsert_oauth_account(&account_id, &kind, &email, &name)?;
    session.store(&account.id, &tokens.access_token, tokens.expires_in);

    Ok(account)
}

/// Keeps the shared flow slot accurate on every exit path, including the
/// timeout, a provider error, and a cancelled sign-in.
struct FlowGuard<'a> {
    flow: &'a oauth::OAuthFlow,
    flag: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for FlowGuard<'_> {
    fn drop(&mut self) {
        self.flow.finish(&self.flag);
    }
}

/// Stops a sign-in that is still waiting for the browser.
///
/// The dialog calls this when it is closed, so a closed browser tab never
/// leaves MailFlow stuck on "Waiting for Google…" until the timeout.
#[tauri::command]
pub fn cancel_add_account(flow: State<'_, oauth::OAuthFlow>) -> bool {
    flow.cancel()
}

/// Refuses a Microsoft consent that dropped the mail scopes.
fn refuse_missing_microsoft_scopes(granted: Option<&str>) -> Result<(), AppError> {
    let Some(granted) = granted else {
        return Ok(());
    };

    let missing = ["Mail.ReadWrite", "Mail.Send"]
        .into_iter()
        .filter(|required| {
            !granted
                .split_whitespace()
                .any(|value| value.eq_ignore_ascii_case(required) || value.ends_with(required))
        })
        .collect::<Vec<_>>();

    if missing.is_empty() {
        Ok(())
    } else {
        Err(AppError::OAuth(
            "Microsoft did not grant mail access. Connect again and keep every permission checked."
                .into(),
        ))
    }
}

/// Removes an account, its cached mail, and its stored token.
#[tauri::command]
pub fn remove_account(database: State<'_, Database>, account_id: String) -> Result<(), AppError> {
    oauth::forget_refresh_token(&account_id);
    database.delete_account(&account_id)
}

fn pretty_name(email: &str) -> String {
    let local = email.split('@').next().unwrap_or(email);
    let mut words = Vec::new();

    for part in local.split(['.', '_', '-']) {
        if part.is_empty() {
            continue;
        }

        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            words.push(format!("{}{}", first.to_uppercase(), characters.as_str()));
        }
    }

    if words.is_empty() {
        email.to_string()
    } else {
        words.join(" ")
    }
}

/// The local backup's path, counts, size, and options.
#[tauri::command]
pub fn archive_status(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
) -> Result<ArchiveStatus, AppError> {
    archive.status(&database)
}

/// Saves the attachment cap; the path itself changes through `archive_move`.
#[tauri::command]
pub fn archive_set_options(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    options: ArchiveOptions,
) -> Result<ArchiveStatus, AppError> {
    archive.set_options(&database, options)
}

/// Opens the native folder picker; it has no side effects of its own.
#[tauri::command]
pub async fn archive_pick_folder() -> Result<Option<String>, AppError> {
    let path = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choose a backup folder")
            .pick_folder()
    })
    .await
    .map_err(|_| AppError::State("The folder picker closed unexpectedly.".into()))?;

    Ok(path.map(|path| path.display().to_string()))
}

/// Opens, creates, or moves the archive to a folder chosen by the person.
#[tauri::command]
pub fn archive_move(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    path: String,
    mode: String,
) -> Result<ArchiveStatus, AppError> {
    archive.move_to(&database, &path, &mode)
}

/// Shows the archive root in Explorer.
#[tauri::command]
pub fn archive_open_folder(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
) -> Result<(), AppError> {
    archive.open_folder(&database)
}

/// Checks the database and the attachment folder without changing either.
#[tauri::command]
pub fn archive_verify(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
) -> Result<ArchiveVerify, AppError> {
    archive.verify(&database)
}

/// Copies the selected cached messages, then downloads their attachments.
#[tauri::command]
pub async fn archive_backup_messages(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    message_ids: Vec<String>,
) -> Result<ArchiveJobStarted, AppError> {
    if message_ids.is_empty() {
        return Err(AppError::InvalidData(
            "Select at least one message to back up.".into(),
        ));
    }

    let real: std::collections::HashSet<String> = database
        .real_accounts()?
        .into_iter()
        .map(|account| account.id)
        .collect();

    let mut account_id = String::new();
    for id in &message_ids {
        let (owner, provider_id) = split_id(id)?;
        if provider_id.is_empty() {
            return Err(AppError::InvalidData("That message id is malformed.".into()));
        }
        if !real.contains(&owner) {
            return Err(AppError::InvalidData(
                "Sample messages have no mailbox to back up.".into(),
            ));
        }
        if account_id.is_empty() {
            account_id = owner;
        }
    }

    let target = format!("{} selected message(s)", message_ids.len());
    let job = archive.begin_job("messages", &account_id, &target)?;
    let job_id = job.id.clone();

    tauri::async_runtime::spawn(async move {
        crate::archive::job::run_messages(app, message_ids).await;
    });

    Ok(ArchiveJobStarted { job_id })
}

/// Crawls one folder with the archive's own cursor.
#[tauri::command]
pub async fn archive_backup_folder(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    account_id: String,
    folder: String,
    full: Option<bool>,
) -> Result<ArchiveJobStarted, AppError> {
    let folder = normalize_folder(Some(&folder));

    if folder == "starred" || folder == "important" {
        return Err(AppError::InvalidData(
            "Starred and Important are views over the other folders, so back up the folder itself."
                .into(),
        ));
    }
    if !providers::is_supported_folder(&folder) {
        return Err(AppError::InvalidData(format!(
            "There is no folder called {folder}."
        )));
    }

    let account = real_account(&database, &account_id)?;
    let provider = providers::for_kind(&account.kind).ok_or_else(|| {
        AppError::InvalidData("This build cannot read that account type.".into())
    })?;
    if !provider.folders().contains(&folder.as_str()) {
        return Err(AppError::InvalidData(format!(
            "This account has no folder called {folder}."
        )));
    }

    let email = database
        .account(&account_id)?
        .map(|account| account.email)
        .unwrap_or_else(|| account_id.clone());
    let target = format!("{email} · {folder}");
    let job = archive.begin_job("folder", &account_id, &target)?;
    let job_id = job.id.clone();

    tauri::async_runtime::spawn(async move {
        crate::archive::job::run_folder(app, account_id, folder, full.unwrap_or(false)).await;
    });

    Ok(ArchiveJobStarted { job_id })
}

/// Every sender rule, for Settings.
#[tauri::command]
pub fn archive_list_rules(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
) -> Result<Vec<ArchiveRule>, AppError> {
    archive.list_rules(&database)
}

/// Stores a sender pattern scoped to one account.
#[tauri::command]
pub fn archive_add_rule(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    account_id: String,
    pattern: String,
) -> Result<ArchiveRule, AppError> {
    real_account(&database, &account_id)?;
    let pattern = sender_pattern(&pattern)?;
    archive.add_rule(&database, &account_id, &pattern)
}

/// Deletes a rule and its cursor; archived mail is never touched.
#[tauri::command]
pub fn archive_delete_rule(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    rule_id: String,
) -> Result<(), AppError> {
    archive.delete_rule(&database, &rule_id)
}

/// Runs a rule against the provider's own sender search.
#[tauri::command]
pub async fn archive_run_rule(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    rule_id: String,
    full: Option<bool>,
) -> Result<ArchiveJobStarted, AppError> {
    let rule = archive
        .rule(&database, &rule_id)?
        .ok_or_else(|| AppError::InvalidData("That rule no longer exists.".into()))?;
    real_account(&database, &rule.account_id)?;

    let email = database
        .account(&rule.account_id)?
        .map(|account| account.email)
        .unwrap_or_else(|| rule.account_id.clone());
    let target = format!("{email} · from {}", rule.pattern);
    let job = archive.begin_job("rule", &rule.account_id, &target)?;
    let job_id = job.id.clone();

    tauri::async_runtime::spawn(async move {
        crate::archive::job::run_rule(app, rule_id, full.unwrap_or(false)).await;
    });

    Ok(ArchiveJobStarted { job_id })
}

/// Raises the running job's cancel flag; the page in flight is committed first.
#[tauri::command]
pub fn archive_cancel(archive: State<'_, ArchiveState>) -> bool {
    archive.cancel_job()
}

/// Archived provider ids for one account, so the inbox can draw its badge.
#[tauri::command]
pub fn archive_marks(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    account_id: String,
) -> Result<Vec<ArchiveMark>, AppError> {
    archive.marks(&database, &account_id)
}

/// One page of the local archive for the browser screen.
#[tauri::command]
pub fn archive_list_messages(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    account_id: String,
    folder: Option<String>,
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<ArchivedMessage>, AppError> {
    let folder = folder.filter(|value| !value.trim().is_empty());
    let search = search.unwrap_or_default();
    let limit = limit.unwrap_or(100).clamp(1, 500);
    let offset = offset.unwrap_or(0).max(0);
    archive.archived_messages(&database, &account_id, folder.as_deref(), &search, limit, offset)
}

/// How many saved messages the same filter matches.
#[tauri::command]
pub fn archive_count_messages(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    account_id: String,
    folder: Option<String>,
    search: Option<String>,
) -> Result<i64, AppError> {
    let folder = folder.filter(|value| !value.trim().is_empty());
    archive.archived_count(
        &database,
        &account_id,
        folder.as_deref(),
        &search.unwrap_or_default(),
    )
}

/// One saved message with its body and attachment metadata.
#[tauri::command]
pub fn archive_get_message(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    message_id: String,
) -> Result<Option<ArchivedMessageDetail>, AppError> {
    let (account_id, provider_id) = split_id(&message_id)?;
    archive.archived_message(&database, &account_id, &provider_id)
}

/// Saves one archived attachment where the person chooses.
///
/// The bytes come from the archive folder, never from a provider, so this works
/// with no network and no connected account.
#[tauri::command]
pub async fn archive_save_attachment(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    message_id: String,
    attachment_id: String,
) -> Result<Option<String>, AppError> {
    let (account_id, provider_id) = split_id(&message_id)?;
    let Some((filename, bytes)) =
        archive.archived_attachment(&database, &account_id, &provider_id, &attachment_id)?
    else {
        return Err(AppError::InvalidData(
            "That attachment is not stored in the local archive.".into(),
        ));
    };

    let directory = app.path().download_dir().ok();
    let suggested = safe_file_name(&filename);
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save archived attachment")
            .set_file_name(&suggested);
        if let Some(directory) = directory {
            dialog = dialog.set_directory(directory);
        }
        dialog.save_file()
    })
    .await
    .map_err(|_| AppError::State("The save dialog closed unexpectedly.".into()))?;

    let Some(path) = chosen else {
        return Ok(None);
    };

    std::fs::write(&path, bytes)
        .map_err(|error| AppError::State(format!("Could not save the attachment: {error}")))?;

    Ok(Some(path.display().to_string()))
}

/// Builds a preview of one saved attachment.
///
/// The bytes come from the archive folder, never from a provider, so this works
/// with no network and no connected account.
#[tauri::command]
pub async fn archive_preview_attachment(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    message_id: String,
    attachment_id: String,
) -> Result<AttachmentPreview, AppError> {
    let (account_id, provider_id) = split_id(&message_id)?;
    let Some((filename, bytes)) =
        archive.archived_attachment(&database, &account_id, &provider_id, &attachment_id)?
    else {
        return Err(AppError::InvalidData(
            "That attachment is not stored in the local archive.".into(),
        ));
    };
    render_preview(filename, bytes).await
}

/// Deletes one saved copy. The provider mailbox is never touched.
#[tauri::command]
pub fn archive_delete_message(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    message_id: String,
) -> Result<bool, AppError> {
    let (account_id, provider_id) = split_id(&message_id)?;
    Ok(archive.delete_archived_message(&database, &account_id, &provider_id)? > 0)
}

/// Empties one account's saved copies, keeping its sender rules.
#[tauri::command]
pub fn archive_clear(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    account_id: String,
) -> Result<ArchiveDeleteResult, AppError> {
    archive.clear_archived(&database, &account_id)
}

/// Deletes the archive database and attachment folder.
#[tauri::command]
pub fn archive_delete_backup(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
) -> Result<(), AppError> {
    archive.delete_backup(&database)
}

/// Streams every archived message into one `.mbox`.
///
/// With no `path`, the native save dialog chooses the file; cancelling it
/// returns `None` instead of an error.
#[tauri::command]
pub async fn archive_export_mbox(
    app: tauri::AppHandle,
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    path: Option<String>,
) -> Result<Option<ArchiveExport>, AppError> {
    let store = archive.store(&database)?;

    let target = match path.filter(|value| !value.trim().is_empty()) {
        Some(path) => PathBuf::from(path),
        None => {
            let directory = app
                .path()
                .document_dir()
                .or_else(|_| app.path().download_dir())
                .ok();
            let suggested = format!(
                "mailflow-archive-{}.mbox",
                Local::now().format("%Y-%m-%d")
            );

            let chosen = tauri::async_runtime::spawn_blocking(move || {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("Export the archive")
                    .set_file_name(&suggested)
                    .add_filter("Mailbox", &["mbox"]);
                if let Some(directory) = directory {
                    dialog = dialog.set_directory(directory);
                }
                dialog.save_file()
            })
            .await
            .map_err(|_| AppError::State("The save dialog closed unexpectedly.".into()))?;

            match chosen {
                Some(path) => path,
                None => return Ok(None),
            }
        }
    };

    let report = tauri::async_runtime::spawn_blocking(move || export::run(&store, &target))
        .await
        .map_err(|_| AppError::State("The export stopped unexpectedly.".into()))??;

    Ok(Some(report))
}

/// Confirms an account is real (not the bundled sample data).
fn real_account(database: &Database, account_id: &str) -> Result<crate::db::StoredAccount, AppError> {
    let account = database
        .stored_account(account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;

    let is_real = database
        .real_accounts()?
        .iter()
        .any(|candidate| candidate.id == account.id);

    if is_real {
        Ok(account)
    } else {
        Err(AppError::InvalidData(
            "Sample accounts have no mailbox to back up.".into(),
        ))
    }
}

/// Trims a sender pattern and refuses anything that could break out of the
/// provider's search expression.
fn sender_pattern(value: &str) -> Result<String, AppError> {
    let pattern = value.trim();

    if pattern.is_empty() {
        return Err(AppError::InvalidData("A rule needs a sender to match.".into()));
    }
    if pattern.chars().count() > 120 {
        return Err(AppError::InvalidData(
            "A sender pattern is limited to 120 characters.".into(),
        ));
    }
    if pattern
        .chars()
        .any(|character| character.is_control() || matches!(character, '"' | '\'' | '\\' | '(' | ')'))
    {
        return Err(AppError::InvalidData(
            "A sender pattern cannot contain quotes, brackets, or line breaks.".into(),
        ));
    }

    Ok(pattern.to_string())
}

/// The notification choices saved in the working database.
#[tauri::command]
pub fn notification_settings(
    database: State<'_, Database>,
) -> Result<NotificationSettings, AppError> {
    database.notification_settings()
}

/// Saves the notification choices; an unknown scope is refused in the database
/// layer, so neither the dialog nor a future caller can store one.
#[tauri::command]
pub fn set_notification_settings(
    database: State<'_, Database>,
    settings: NotificationSettings,
) -> Result<(), AppError> {
    database.set_notification_settings(&settings)
}

/// Shows one desktop notification whatever the saved switches say, so the
/// person can confirm Windows delivers them. Focus Assist can still hide it.
#[tauri::command]
pub fn test_notification(app: tauri::AppHandle) -> Result<(), AppError> {
    use tauri_plugin_notification::NotificationExt;

    app.notification()
        .builder()
        .title("MailFlow — test notification")
        .body("Windows delivered this test. New mail will look like this.")
        .show()
        .map_err(|error| AppError::State(format!("The test notification failed: {error}")))
}

#[cfg(test)]
mod tests {
    use super::single_account;

    #[test]
    fn a_named_account_is_returned_as_is() {
        assert_eq!(single_account(Some("google_1")), Some("google_1"));
    }

    #[test]
    fn all_is_not_a_single_account() {
        assert_eq!(single_account(Some("all")), None);
    }

    #[test]
    fn an_empty_id_is_not_a_single_account() {
        assert_eq!(single_account(Some("")), None);
    }

    #[test]
    fn a_missing_id_is_not_a_single_account() {
        assert_eq!(single_account(None), None);
    }
}
