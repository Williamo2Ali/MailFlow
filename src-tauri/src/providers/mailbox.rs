//! Mailbox writes, dispatched by provider kind.
//!
//! Reading is provider-neutral through `MailProvider`. Writes have no shared
//! shape worth a trait — Gmail uses labels and Microsoft uses folders,
//! categories, and flags — so the command layer passes MailFlow's vocabulary
//! here and each adapter translates it.

use crate::error::AppError;

use super::{
    google, microsoft, DraftHeaders, DraftRef, OutgoingMessage, RemoteLabel, SendReceipt,
};

fn unsupported(kind: &str, feature: &str) -> AppError {
    AppError::Config(format!(
        "{feature} is not available for {kind} accounts in this build."
    ))
}

pub async fn modify(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message_id: &str,
    add: &[&str],
    remove: &[&str],
) -> Result<(), AppError> {
    match kind {
        "google" => google::modify_message(http, token, message_id, add, remove).await,
        "microsoft" => microsoft::modify(http, token, message_id, add, remove).await,
        other => Err(unsupported(other, "Changing messages")),
    }
}

pub async fn trash(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message_id: &str,
) -> Result<(), AppError> {
    match kind {
        "google" => google::trash_message(http, token, message_id).await,
        "microsoft" => microsoft::trash(http, token, message_id).await,
        other => Err(unsupported(other, "Moving messages to trash")),
    }
}

/// Every message id the provider currently holds in its trash folder.
pub async fn trash_message_ids(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
) -> Result<Vec<String>, AppError> {
    match kind {
        "google" => google::trash_message_ids(http, token).await,
        "microsoft" => microsoft::trash_message_ids(http, token).await,
        other => Err(unsupported(other, "Emptying the trash")),
    }
}

/// Deletes messages for good. Returns (deleted, failed).
///
/// Only reachable from the Trash folder: the command layer refuses any message
/// whose cached folder is not `trash`.
pub async fn delete_forever(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    ids: &[String],
) -> Result<(u32, u32), AppError> {
    match kind {
        "google" => google::delete_messages_forever(http, token, ids)
            .await
            .map(|deleted| (deleted, 0)),
        "microsoft" => microsoft::delete_messages_forever(http, token, ids).await,
        other => Err(unsupported(other, "Deleting messages permanently")),
    }
}

/// Deletes one message for good.
pub async fn delete_message_forever(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    id: &str,
) -> Result<(), AppError> {
    match kind {
        "google" => google::delete_message_forever(http, token, id).await,
        "microsoft" => microsoft::delete_message_forever(http, token, id).await,
        other => Err(unsupported(other, "Deleting messages permanently")),
    }
}

pub async fn list_labels(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
) -> Result<Vec<RemoteLabel>, AppError> {
    match kind {
        "google" => google::list_labels(http, token).await,
        "microsoft" => microsoft::list_labels(http, token).await,
        other => Err(unsupported(other, "Labels")),
    }
}

pub async fn create_label(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    name: &str,
) -> Result<RemoteLabel, AppError> {
    match kind {
        "google" => google::create_label(http, token, name).await,
        "microsoft" => microsoft::create_label(http, token, name).await,
        other => Err(unsupported(other, "Creating labels")),
    }
}

pub async fn rename_label(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    provider_id: &str,
    name: &str,
) -> Result<(), AppError> {
    match kind {
        "google" => google::rename_label(http, token, provider_id, name)
            .await
            .map(|_| ()),
        "microsoft" => microsoft::rename_label(http, token, provider_id, name).await,
        other => Err(unsupported(other, "Renaming labels")),
    }
}

pub async fn send_message(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message: &OutgoingMessage<'_>,
) -> Result<SendReceipt, AppError> {
    match kind {
        "google" => google::send_message(http, token, message).await,
        "microsoft" => microsoft::send_message(http, token, message).await,
        other => Err(unsupported(other, "Sending mail")),
    }
}

pub async fn create_draft(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message: &OutgoingMessage<'_>,
) -> Result<DraftRef, AppError> {
    match kind {
        "google" => google::create_draft(http, token, message).await,
        "microsoft" => microsoft::create_draft(http, token, message).await,
        other => Err(unsupported(other, "Saving drafts")),
    }
}

pub async fn update_draft(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    draft_id: &str,
    message: &OutgoingMessage<'_>,
) -> Result<(), AppError> {
    match kind {
        "google" => google::update_draft(http, token, draft_id, message).await,
        "microsoft" => microsoft::update_draft(http, token, draft_id, message).await,
        other => Err(unsupported(other, "Saving drafts")),
    }
}

pub async fn send_draft(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    draft_id: &str,
) -> Result<SendReceipt, AppError> {
    match kind {
        "google" => google::send_draft(http, token, draft_id).await,
        "microsoft" => microsoft::send_draft(http, token, draft_id).await,
        other => Err(unsupported(other, "Sending drafts")),
    }
}

pub async fn find_draft(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message_id: &str,
) -> Result<Option<String>, AppError> {
    match kind {
        "google" => google::find_draft(http, token, message_id).await,
        "microsoft" => microsoft::find_draft(http, token, message_id).await,
        other => Err(unsupported(other, "Drafts")),
    }
}

pub async fn draft_details(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message_id: &str,
) -> Result<Option<DraftHeaders>, AppError> {
    match kind {
        "google" => google::draft_details(http, token, message_id).await,
        "microsoft" => microsoft::draft_details(http, token, message_id).await,
        other => Err(unsupported(other, "Drafts")),
    }
}

pub async fn draft_by_id(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    draft_id: &str,
) -> Result<DraftHeaders, AppError> {
    match kind {
        "google" => google::draft_by_id(http, token, draft_id).await,
        "microsoft" => microsoft::draft_by_id(http, token, draft_id).await,
        other => Err(unsupported(other, "Drafts")),
    }
}

pub async fn download_attachment(
    http: &reqwest::Client,
    token: &str,
    kind: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>, AppError> {
    match kind {
        "google" => google::download_attachment(http, token, message_id, attachment_id).await,
        "microsoft" => microsoft::download_attachment(http, token, message_id, attachment_id).await,
        other => Err(unsupported(other, "Downloading attachments")),
    }
}
