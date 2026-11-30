//! Microsoft Graph adapter.
//!
//! Graph speaks JSON and has no label system, so the mapping to MailFlow's
//! vocabulary lives here: system folders become folders, categories become
//! labels, `flagStatus` becomes starred, and a move to Deleted Items is the
//! recoverable trash. Read-only sync goes through `MailProvider`; writes are
//! the free functions below, reached through `providers::mailbox`.

use std::collections::HashMap;

use base64::Engine;
use chrono::{DateTime, Local};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::AppError;

use super::text::{
    html_links, html_to_text, initials, normalize_text, preview, sanitize_html, tone,
};
use super::{
    BounceInfo, DraftHeaders, DraftRef, FetchedAttachment, FetchedMessage, MailProvider,
    MessagePage, OutgoingMessage, PageRequest, RemoteLabel, SendReceipt,
};

const GRAPH: &str = "https://graph.microsoft.com/v1.0";

/// Microsoft's adapter. Stateless: the account, its token, and its cursor all
/// arrive with each request.
pub struct Microsoft;

impl MailProvider for Microsoft {
    /// Graph has a real system folder for every MailFlow folder.
    fn folders(&self) -> &'static [&'static str] {
        &super::FOLDERS
    }

    fn fetch_folder<'a>(
        &'a self,
        request: PageRequest<'a>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<MessagePage, AppError>> + Send + 'a>,
    > {
        Box::pin(fetch_folder(request))
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct MessageList {
    #[serde(default)]
    value: Vec<Message>,
    #[serde(default, rename = "@odata.nextLink")]
    next_link: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Message {
    #[serde(default)]
    id: String,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    from: Option<Recipient>,
    #[serde(default)]
    to_recipients: Vec<Recipient>,
    /// The headers Graph exposes, used to read a bounce's failed recipients.
    #[serde(default)]
    internet_message_headers: Vec<InternetHeader>,
    #[serde(default)]
    received_date_time: Option<String>,
    #[serde(default)]
    is_read: Option<bool>,
    #[serde(default)]
    importance: Option<String>,
    #[serde(default)]
    flag: Option<Flag>,
    #[serde(default)]
    body_preview: Option<String>,
    #[serde(default)]
    body: Option<Body>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    parent_folder_id: Option<String>,
    #[serde(default)]
    has_attachments: Option<bool>,
    #[serde(default)]
    attachments: Vec<Attachment>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Recipient {
    #[serde(default)]
    email_address: Option<EmailAddress>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct EmailAddress {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    address: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct InternetHeader {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Flag {
    #[serde(default)]
    flag_status: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Body {
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    content: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Attachment {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    is_inline: Option<bool>,
    /// Only present on the single-attachment download response.
    #[serde(default)]
    content_bytes: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Folder {
    #[serde(default)]
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    well_known_name: Option<String>,
}

#[derive(Deserialize, Default)]
struct FolderList {
    #[serde(default)]
    value: Vec<Folder>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Category {
    #[serde(default)]
    display_name: String,
}

#[derive(Deserialize, Default)]
struct CategoryList {
    #[serde(default)]
    value: Vec<Category>,
}

/// Fetches one slice of one folder for one account.
///
/// Graph returns the newest messages first and a full `nextLink` for the rest,
/// so the first request carries no cursor and later ones carry that link.
async fn fetch_folder(request: PageRequest<'_>) -> Result<MessagePage, AppError> {
    let PageRequest {
        http,
        access_token,
        folder,
        limit,
        cursor,
        query,
    } = request;

    let first = match query {
        Some(query) => search_url(query, limit, true)?,
        None => first_page_url(folder, limit)?,
    };

    let url = match cursor.filter(|value| value.starts_with("http")) {
        Some(next) => next.to_string(),
        None => first,
    };

    // One folder listing per page, so a starred message knows which folder it
    // actually sits in instead of inheriting the query that found it.
    let folders = load_folders(http, access_token).await.unwrap_or_default();

    let mut without_attachments = false;
    let mut list: MessageList = match get_json(http, &url, access_token).await {
        Ok(list) => list,
        // Some tenants refuse `$expand=attachments` on a search request. The
        // page is still useful, so ask for it again and load attachments one
        // message at a time below.
        Err(AppError::OAuth(text))
            if query.is_some()
                && cursor.is_none()
                && (text.contains("status 400") || text.contains("BadRequest") || text.contains("Invalid")) =>
        {
            without_attachments = true;
            let retry = search_url(query.unwrap_or_default(), limit, false)?;
            get_json(http, &retry, access_token).await?
        }
        Err(error) => return Err(error),
    };

    if without_attachments {
        for message in &mut list.value {
            if message.has_attachments.unwrap_or(false) && message.attachments.is_empty() {
                message.attachments = load_attachments(http, access_token, &message.id)
                    .await
                    .unwrap_or_default();
            }
        }
    }

    let messages = list
        .value
        .into_iter()
        .map(|message| convert(message, &folders))
        .collect();

    Ok(MessagePage {
        messages,
        next_page_token: list.next_link.filter(|token| !token.is_empty()),
    })
}

/// A sender-rule search. Graph rejects `$orderby` together with `$search`.
fn search_url(query: &str, limit: u32, with_attachments: bool) -> Result<String, AppError> {
    let mut url = reqwest::Url::parse(&format!("{GRAPH}/me/messages"))
        .map_err(|_| AppError::State("Could not build the Microsoft request.".into()))?;
    {
        let mut params = url.query_pairs_mut();
        params.append_pair(
            "$select",
            "id,subject,from,toRecipients,receivedDateTime,isRead,importance,flag,bodyPreview,body,categories,parentFolderId,hasAttachments,internetMessageHeaders",
        );
        if with_attachments {
            params.append_pair(
                "$expand",
                "attachments($select=id,name,contentType,size,isInline)",
            );
        }
        params.append_pair("$search", &format!("\"from:{query}\""));
        params.append_pair("$top", &limit.to_string());
    }
    Ok(url.into())
}

/// The attachment list for one message, used when a search page cannot expand.
async fn load_attachments(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
) -> Result<Vec<Attachment>, AppError> {
    #[derive(Deserialize, Default)]
    struct AttachmentList {
        #[serde(default)]
        value: Vec<Attachment>,
    }

    let url = format!(
        "{GRAPH}/me/messages/{message_id}/attachments?$select=id,name,contentType,size,isInline"
    );
    let list: AttachmentList = get_json(http, &url, token).await?;
    Ok(list.value)
}

/// Builds the first request for a folder. Starred and important are filters
/// over every folder, because Graph has no global folder for either.
fn first_page_url(folder: &str, limit: u32) -> Result<String, AppError> {
    let base = if folder == "starred" || folder == "important" {
        format!("{GRAPH}/me/messages")
    } else {
        let name = graph_folder(folder).ok_or_else(|| {
            AppError::InvalidData(format!("Microsoft has no folder called {folder}."))
        })?;
        format!("{GRAPH}/me/mailFolders/{name}/messages")
    };

    let mut url = reqwest::Url::parse(&base)
        .map_err(|_| AppError::State("Could not build the Microsoft request.".into()))?;
    {
        let mut params = url.query_pairs_mut();
        params.append_pair(
            "$select",
            "id,subject,from,toRecipients,receivedDateTime,isRead,importance,flag,bodyPreview,body,categories,parentFolderId,hasAttachments,internetMessageHeaders",
        );
        params.append_pair(
            "$expand",
            "attachments($select=id,name,contentType,size,isInline)",
        );
        params.append_pair("$top", &limit.to_string());
        params.append_pair("$orderby", "receivedDateTime desc");

        if folder == "starred" {
            params.append_pair("$filter", "flag/flagStatus eq 'flagged'");
        } else if folder == "important" {
            params.append_pair("$filter", "importance eq 'high'");
        }
    }

    Ok(url.into())
}

/// Maps a MailFlow folder to Graph's well-known folder name.
fn graph_folder(folder: &str) -> Option<&'static str> {
    match folder {
        "inbox" => Some("inbox"),
        "sent" => Some("sentitems"),
        "drafts" => Some("drafts"),
        "spam" => Some("junkemail"),
        "trash" => Some("deleteditems"),
        "archive" => Some("archive"),
        _ => None,
    }
}

/// Reads the mailbox's folder ids and their MailFlow names.
async fn load_folders(
    http: &reqwest::Client,
    token: &str,
) -> Result<HashMap<String, String>, AppError> {
    let url = format!("{GRAPH}/me/mailFolders?$top=200&$select=id,displayName,wellKnownName");
    let list: FolderList = get_json(http, &url, token).await?;

    let mut folders = HashMap::new();
    for folder in list.value {
        let key = folder_key(&folder);
        folders.insert(folder.id, key);
    }

    Ok(folders)
}

fn folder_key(folder: &Folder) -> String {
    match folder.well_known_name.as_deref() {
        Some("inbox") => "inbox",
        Some("sentitems") => "sent",
        Some("drafts") => "drafts",
        Some("deleteditems") => "trash",
        Some("junkemail") => "spam",
        Some("archive") => "archive",
        _ => match folder
            .display_name
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "inbox" => "inbox",
            "sent items" | "sent" => "sent",
            "drafts" => "drafts",
            "deleted items" | "deleted" => "trash",
            "junk email" | "junk" => "spam",
            _ => "archive",
        },
    }
    .to_string()
}

fn convert(message: Message, folders: &HashMap<String, String>) -> FetchedMessage {
    let (sender, address) = match message
        .from
        .as_ref()
        .and_then(|from| from.email_address.as_ref())
    {
        Some(email) => {
            let address = email.address.clone().unwrap_or_default();
            let name = email.name.clone().unwrap_or_default();
            if name.trim().is_empty() {
                super::text::parse_from(&address)
            } else {
                (name, address)
            }
        }
        None => ("Unknown sender".into(), String::new()),
    };

    let recipients = message
        .to_recipients
        .iter()
        .filter_map(|recipient| recipient.email_address.as_ref())
        .map(|email| {
            let address = email.address.clone().unwrap_or_default();
            let name = email.name.clone().unwrap_or_default();
            if name.trim().is_empty() {
                address
            } else {
                format!("{} <{}>", name.trim(), address)
            }
        })
        .filter(|value| !value.trim().is_empty())
        .collect::<Vec<_>>()
        .join(", ");

    let subject = message
        .subject
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "(no subject)".into());

    let header_value = |name: &str| {
        message
            .internet_message_headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.clone())
            .unwrap_or_default()
    };
    let in_reply_to = header_value("In-Reply-To");
    let references = header_value("References");
    let rfc_message_id = header_value("Message-ID");
    let failed_recipients = header_value("X-Failed-Recipients");
    let bounce = (!failed_recipients.trim().is_empty()).then(|| BounceInfo {
        recipients: failed_recipients,
        status: String::new(),
        detail: String::new(),
    });

    let html = message
        .body
        .as_ref()
        .filter(|body| {
            body.content_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("html"))
        })
        .and_then(|body| body.content.clone())
        .unwrap_or_default();

    // Graph does not return `List-Unsubscribe` in the default selection, so the
    // message's own unsubscribe link is what the reading pane can offer.
    let found = html_links(&html);

    let body = message
        .body
        .as_ref()
        .map(|body| {
            let content = body.content.as_deref().unwrap_or_default();
            if body
                .content_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("html"))
            {
                html_to_text(content)
            } else {
                normalize_text(content)
            }
        })
        .unwrap_or_default();

    let received_at = message
        .received_date_time
        .as_deref()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|moment| moment.with_timezone(&Local).to_rfc3339())
        .unwrap_or_else(|| Local::now().to_rfc3339());

    let attachments: Vec<FetchedAttachment> = message
        .attachments
        .into_iter()
        .filter(|attachment| !attachment.is_inline.unwrap_or(false))
        .filter_map(|attachment| {
            let name = attachment.name?;
            if name.trim().is_empty() {
                return None;
            }
            Some(FetchedAttachment {
                provider_id: attachment.id,
                filename: name,
                mime_type: attachment
                    .content_type
                    .unwrap_or_else(|| "application/octet-stream".into()),
                size: attachment.size.unwrap_or(0),
            })
        })
        .collect();

    let folder = message
        .parent_folder_id
        .as_deref()
        .and_then(|id| folders.get(id).cloned())
        .unwrap_or_else(|| "archive".into());

    let has_attachments = !attachments.is_empty() || message.has_attachments.unwrap_or(false);

    FetchedMessage {
        provider_id: message.id,
        rfc_message_id,
        initials: initials(&sender, &address),
        tone: tone(&address),
        sender,
        address,
        recipients,
        in_reply_to,
        references,
        bounce,
        subject,
        preview: preview(message.body_preview.as_deref().unwrap_or_default()),
        received_at,
        unread: !message.is_read.unwrap_or(true),
        starred: message
            .flag
            .as_ref()
            .and_then(|flag| flag.flag_status.as_deref())
            == Some("flagged"),
        // Graph's "high" is the closest thing to Gmail's IMPORTANT label.
        important: message.importance.as_deref() == Some("high"),
        has_attachments,
        body,
        body_html: sanitize_html(&html),
        links: found.links,
        unsubscribe: found.unsubscribe,
        attachments,
        folder,
        label_ids: message.categories,
    }
}

/// Applies MailFlow's Gmail-shaped actions to a Graph message.
///
/// `STARRED`, `UNREAD`, `INBOX`, `SPAM`, and `IMPORTANT` are the system tokens
/// the command layer uses; every other token is a category the person created.
pub async fn modify(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
    add: &[&str],
    remove: &[&str],
) -> Result<(), AppError> {
    let wants_spam = add.contains(&"SPAM");
    let leaves_inbox = remove.contains(&"INBOX") || wants_spam;

    if wants_spam {
        move_message(http, token, message_id, "junkemail").await?;
    } else if leaves_inbox {
        move_message(http, token, message_id, "archive").await?;
    }

    let mut patch = serde_json::Map::new();
    if add.contains(&"STARRED") {
        patch.insert("flag".into(), json!({ "flagStatus": "flagged" }));
    }
    if remove.contains(&"STARRED") {
        patch.insert("flag".into(), json!({ "flagStatus": "notFlagged" }));
    }
    if add.contains(&"UNREAD") {
        patch.insert("isRead".into(), json!(false));
    }
    if remove.contains(&"UNREAD") {
        patch.insert("isRead".into(), json!(true));
    }
    if add.contains(&"IMPORTANT") {
        patch.insert("importance".into(), json!("high"));
    }
    if remove.contains(&"IMPORTANT") {
        patch.insert("importance".into(), json!("normal"));
    }

    let categories = category_changes(add, remove);
    if !categories.is_empty() {
        let current = message_categories(http, token, message_id)
            .await
            .unwrap_or_default();
        let mut merged = current;
        for (name, keep) in categories {
            if keep {
                if !merged.iter().any(|category| category == &name) {
                    merged.push(name);
                }
            } else {
                merged.retain(|category| category != &name);
            }
        }
        patch.insert("categories".into(), json!(merged));
    }

    if !patch.is_empty() {
        patch_message(http, token, message_id, Value::Object(patch)).await?;
    }

    Ok(())
}

/// The category tokens in an action, ignoring the system ones.
fn category_changes<'a>(add: &[&'a str], remove: &[&'a str]) -> Vec<(String, bool)> {
    const SYSTEM: [&str; 5] = ["STARRED", "UNREAD", "INBOX", "SPAM", "IMPORTANT"];

    add.iter()
        .filter(|label| !SYSTEM.contains(label))
        .map(|label| (label.to_string(), true))
        .chain(
            remove
                .iter()
                .filter(|label| !SYSTEM.contains(label))
                .map(|label| (label.to_string(), false)),
        )
        .collect()
}

async fn message_categories(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
) -> Result<Vec<String>, AppError> {
    #[derive(Deserialize, Default)]
    struct Categories {
        #[serde(default)]
        categories: Vec<String>,
    }

    let message: Categories = get_json(
        http,
        &format!("{GRAPH}/me/messages/{message_id}?$select=categories"),
        token,
    )
    .await?;
    Ok(message.categories)
}

async fn move_message(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
    destination: &str,
) -> Result<(), AppError> {
    post_action(
        http,
        &format!("{GRAPH}/me/messages/{message_id}/move"),
        token,
        &json!({ "destinationId": destination }),
    )
    .await
}

async fn patch_message(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
    body: Value,
) -> Result<(), AppError> {
    let response = http
        .patch(format!("{GRAPH}/me/messages/{message_id}"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .map_err(network)?;
    expect_empty(response).await
}

/// Moves a message to Deleted Items, Microsoft's recoverable trash.
pub async fn trash(http: &reqwest::Client, token: &str, message_id: &str) -> Result<(), AppError> {
    move_message(http, token, message_id, "deleteditems").await
}

/// Every message id currently in Deleted Items, across Graph's pages.
pub async fn trash_message_ids(
    http: &reqwest::Client,
    token: &str,
) -> Result<Vec<String>, AppError> {
    let mut ids = Vec::new();
    let mut url = format!("{GRAPH}/me/mailFolders/deleteditems/messages?$select=id&$top=1000");

    loop {
        let list: MessageList = get_json(http, &url, token).await?;
        ids.extend(
            list.value
                .into_iter()
                .map(|message| message.id)
                .filter(|id| !id.is_empty()),
        );

        match list.next_link.filter(|link| !link.is_empty()) {
            Some(next) => url = next,
            None => break,
        }
    }

    Ok(ids)
}

#[derive(Deserialize, Default)]
struct BatchResponse {
    #[serde(default)]
    responses: Vec<BatchItem>,
}

#[derive(Deserialize, Default)]
struct BatchItem {
    #[serde(default)]
    status: u16,
}

/// Deletes messages for good through Graph's JSON batching (20 requests a call).
///
/// Each item reports its own status, so a message already removed elsewhere
/// does not fail the whole batch. Returns (deleted, failed).
pub async fn delete_messages_forever(
    http: &reqwest::Client,
    token: &str,
    ids: &[String],
) -> Result<(u32, u32), AppError> {
    let mut deleted = 0;
    let mut failed = 0;

    for chunk in ids.chunks(20) {
        let requests: Vec<Value> = chunk
            .iter()
            .enumerate()
            .map(|(index, id)| {
                json!({
                    "id": index.to_string(),
                    "method": "DELETE",
                    "url": format!("/me/messages/{id}"),
                })
            })
            .collect();

        let response = http
            .post(format!("{GRAPH}/$batch"))
            .bearer_auth(token)
            .json(&json!({ "requests": requests }))
            .send()
            .await
            .map_err(network)?;

        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AppError::ReconnectRequired);
        }

        let batch: BatchResponse = read_json(response).await?;
        for item in batch.responses {
            if (200..300).contains(&item.status) {
                deleted += 1;
            } else {
                failed += 1;
            }
        }
    }

    Ok((deleted, failed))
}

/// Deletes one message for good. There is no recovery after this.
///
/// A message Graph already removed counts as success: the caller's goal is that
/// it no longer exists.
pub async fn delete_message_forever(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
) -> Result<(), AppError> {
    let response = http
        .delete(format!("{GRAPH}/me/messages/{message_id}"))
        .bearer_auth(token)
        .send()
        .await
        .map_err(network)?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(());
    }

    expect_empty(response).await
}

/// Reads the account's categories as MailFlow labels.
pub async fn list_labels(
    http: &reqwest::Client,
    token: &str,
) -> Result<Vec<RemoteLabel>, AppError> {
    let list: CategoryList =
        get_json(http, &format!("{GRAPH}/me/outlook/masterCategories"), token).await?;

    Ok(list
        .value
        .into_iter()
        .filter(|category| !category.display_name.trim().is_empty())
        .map(|category| RemoteLabel {
            id: category.display_name.clone(),
            name: category.display_name,
            kind: "user".into(),
            color: None,
        })
        .collect())
}

/// Creates a category. Graph names it; the id is the name itself.
pub async fn create_label(
    http: &reqwest::Client,
    token: &str,
    name: &str,
) -> Result<RemoteLabel, AppError> {
    let response = http
        .post(format!("{GRAPH}/me/outlook/masterCategories"))
        .bearer_auth(token)
        .json(&json!({ "displayName": name, "color": "preset0" }))
        .send()
        .await
        .map_err(network)?;

    let category: Category = read_json(response).await?;
    let name = if category.display_name.is_empty() {
        name.to_string()
    } else {
        category.display_name
    };

    Ok(RemoteLabel {
        id: name.clone(),
        name,
        kind: "user".into(),
        color: None,
    })
}

/// Graph has no rename for a category. MailFlow never deletes, so renaming
/// would silently create a second category and leave the first behind; refusing
/// is the honest answer.
pub async fn rename_label(
    _http: &reqwest::Client,
    _token: &str,
    _provider_id: &str,
    _name: &str,
) -> Result<(), AppError> {
    Err(AppError::Config(
        "Microsoft does not let an app rename a category. Create a new one and assign it instead."
            .into(),
    ))
}

/// Sends one message. Graph keeps its own copy in Sent Items.
pub async fn send_message(
    http: &reqwest::Client,
    token: &str,
    message: &OutgoingMessage<'_>,
) -> Result<SendReceipt, AppError> {
    post_action(
        http,
        &format!("{GRAPH}/me/sendMail"),
        token,
        &json!({ "message": graph_message(message), "saveToSentItems": true }),
    )
    .await?;

    // Graph does not return the id of the copy it files in Sent Items.
    Ok(SendReceipt::default())
}

/// Creates a draft and returns its message id. Graph drafts are messages, so
/// the draft id and the message id are the same string.
pub async fn create_draft(
    http: &reqwest::Client,
    token: &str,
    message: &OutgoingMessage<'_>,
) -> Result<DraftRef, AppError> {
    let response = http
        .post(format!("{GRAPH}/me/messages"))
        .bearer_auth(token)
        .json(&graph_message(message))
        .send()
        .await
        .map_err(network)?;
    let created: CreatedMessage = read_json(response).await?;

    Ok(DraftRef {
        draft_id: created.id.clone(),
        message_id: created.id,
    })
}

#[derive(Deserialize)]
struct CreatedMessage {
    id: String,
}

/// Replaces a draft's content. Graph keeps the same message id.
pub async fn update_draft(
    http: &reqwest::Client,
    token: &str,
    draft_id: &str,
    message: &OutgoingMessage<'_>,
) -> Result<(), AppError> {
    patch_message(http, token, draft_id, graph_message(message)).await
}

/// Sends an existing draft, which also removes it from Drafts.
pub async fn send_draft(
    http: &reqwest::Client,
    token: &str,
    draft_id: &str,
) -> Result<SendReceipt, AppError> {
    post_action(
        http,
        &format!("{GRAPH}/me/messages/{draft_id}/send"),
        token,
        &json!({}),
    )
    .await?;

    Ok(SendReceipt {
        provider_id: Some(draft_id.to_string()),
        thread_id: None,
    })
}

/// Finds the draft behind a message id, or `None` when Graph no longer has it.
pub async fn find_draft(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
) -> Result<Option<String>, AppError> {
    let response = http
        .get(format!(
            "{GRAPH}/me/messages/{message_id}?$select=id,isDraft"
        ))
        .bearer_auth(token)
        .send()
        .await
        .map_err(network)?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }

    #[derive(Deserialize)]
    struct Draft {
        id: String,
        #[serde(default)]
        is_draft: Option<bool>,
    }

    let draft: Draft = read_json(response).await?;
    Ok(draft.is_draft.unwrap_or(true).then_some(draft.id))
}

/// Reads the recipients and content a draft carries.
pub async fn draft_details(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
) -> Result<Option<DraftHeaders>, AppError> {
    let response = http
        .get(format!(
            "{GRAPH}/me/messages/{message_id}?$select=id,isDraft,toRecipients,ccRecipients,bccRecipients"
        ))
        .bearer_auth(token)
        .send()
        .await
        .map_err(network)?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }

    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct Draft {
        #[serde(default)]
        id: String,
        #[serde(default)]
        is_draft: Option<bool>,
    }

    let draft: Draft = read_json(response).await?;
    if !draft.is_draft.unwrap_or(true) || draft.id.is_empty() {
        return Ok(None);
    }

    Ok(Some(draft_by_id(http, token, &draft.id).await?))
}

/// Reads one draft by its own id; a Graph draft and its message share the id.
pub async fn draft_by_id(
    http: &reqwest::Client,
    token: &str,
    draft_id: &str,
) -> Result<DraftHeaders, AppError> {
    let response = http
        .get(format!(
            "{GRAPH}/me/messages/{draft_id}?$select=id,toRecipients,ccRecipients,bccRecipients,body"
        ))
        .bearer_auth(token)
        .send()
        .await
        .map_err(network)?;

    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct Draft {
        #[serde(default)]
        id: String,
        #[serde(default)]
        to_recipients: Vec<Recipient>,
        #[serde(default)]
        cc_recipients: Vec<Recipient>,
        #[serde(default)]
        bcc_recipients: Vec<Recipient>,
        #[serde(default)]
        body: Option<Body>,
    }

    let draft: Draft = read_json(response).await?;
    let content = draft.body.unwrap_or_default();
    let html = content
        .content_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("html"));
    let raw = content.content.unwrap_or_default();

    Ok(DraftHeaders {
        draft_id: if draft.id.is_empty() {
            draft_id.to_string()
        } else {
            draft.id
        },
        to: addresses(&draft.to_recipients),
        cc: addresses(&draft.cc_recipients),
        bcc: addresses(&draft.bcc_recipients),
        body: if html {
            html_to_text(&raw)
        } else {
            normalize_text(&raw)
        },
        body_html: if html { sanitize_html(&raw) } else { String::new() },
    })
}

fn addresses(recipients: &[Recipient]) -> String {
    recipients
        .iter()
        .filter_map(|recipient| recipient.email_address.as_ref())
        .filter_map(|email| email.address.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Builds the Graph JSON for an outgoing message.
fn graph_message(message: &OutgoingMessage<'_>) -> Value {
    let body = match message.html {
        Some(html) => json!({ "contentType": "HTML", "content": html }),
        None => json!({ "contentType": "Text", "content": message.body }),
    };

    let mut object = json!({
        "subject": message.subject,
        "body": body,
        "toRecipients": recipients(message.to),
    });

    if !message.cc.trim().is_empty() {
        object["ccRecipients"] = json!(recipients(message.cc));
    }
    if !message.bcc.trim().is_empty() {
        object["bccRecipients"] = json!(recipients(message.bcc));
    }

    if !message.attachments.is_empty() {
        object["attachments"] = json!(message
            .attachments
            .iter()
            .map(|attachment| json!({
                "@odata.type": "#microsoft.graph.fileAttachment",
                "name": attachment.name,
                "contentType": attachment.mime_type,
                "contentBytes": base64::engine::general_purpose::STANDARD.encode(&attachment.bytes),
            }))
            .collect::<Vec<_>>());
    }

    object
}

fn recipients(value: &str) -> Vec<Value> {
    value
        .split(',')
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .map(|address| json!({ "emailAddress": { "address": address } }))
        .collect()
}

/// Fetches one attachment's bytes.
pub async fn download_attachment(
    http: &reqwest::Client,
    token: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>, AppError> {
    let attachment: Attachment = get_json(
        http,
        &format!("{GRAPH}/me/messages/{message_id}/attachments/{attachment_id}"),
        token,
    )
    .await?;

    let encoded = attachment
        .content_bytes
        .ok_or_else(|| AppError::State("Microsoft returned an empty attachment.".into()))?;
    let cleaned: String = encoded
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();

    base64::engine::general_purpose::STANDARD
        .decode(&cleaned)
        .map_err(|_| AppError::State("Microsoft returned an unreadable attachment.".into()))
}

async fn get_json<T>(http: &reqwest::Client, url: &str, token: &str) -> Result<T, AppError>
where
    T: for<'de> Deserialize<'de>,
{
    let response = http
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(network)?;
    read_json(response).await
}

async fn post_action(
    http: &reqwest::Client,
    url: &str,
    token: &str,
    body: &Value,
) -> Result<(), AppError> {
    let response = http
        .post(url)
        .bearer_auth(token)
        .json(body)
        .send()
        .await
        .map_err(network)?;
    expect_empty(response).await
}

async fn read_json<T>(response: reqwest::Response) -> Result<T, AppError>
where
    T: for<'de> Deserialize<'de>,
{
    let status = response.status();
    let text = response.text().await.map_err(network)?;

    if !status.is_success() {
        return Err(graph_error(status.as_u16(), &text));
    }

    if text.trim().is_empty() {
        return serde_json::from_str("{}")
            .map_err(|_| AppError::OAuth("Microsoft returned an unexpected response.".into()));
    }

    serde_json::from_str(&text)
        .map_err(|_| AppError::OAuth("Microsoft returned an unexpected response.".into()))
}

async fn expect_empty(response: reqwest::Response) -> Result<(), AppError> {
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }

    let text = response.text().await.map_err(network)?;
    Err(graph_error(status.as_u16(), &text))
}

fn graph_error(code: u16, body: &str) -> AppError {
    if code == 401 {
        return AppError::ReconnectRequired;
    }

    #[derive(Deserialize)]
    struct Envelope {
        error: Option<Detail>,
    }

    #[derive(Deserialize)]
    struct Detail {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        code: Option<String>,
    }

    let detail = serde_json::from_str::<Envelope>(body)
        .ok()
        .and_then(|envelope| envelope.error);

    let (reason, message) = detail
        .map(|detail| {
            (
                detail.code.unwrap_or_default(),
                detail.message.unwrap_or_default(),
            )
        })
        .unwrap_or_default();

    let text = match reason.as_str() {
        "ErrorAccessDenied" | "Authorization_RequestDenied" => {
            "Microsoft refused the request: this account is missing the Mail permission. Reconnect and keep every permission checked.".to_string()
        }
        "ErrorQuotaExceeded" | "ApplicationThrottled" => {
            "Microsoft is limiting requests right now. Try again in a minute.".to_string()
        }
        "ErrorItemNotFound" => "That message is no longer in the mailbox.".to_string(),
        _ if !message.is_empty() => message,
        _ => format!("Microsoft returned status {code}."),
    };

    AppError::OAuth(text)
}

fn network(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::Network("Microsoft took too long to answer.".into())
    } else {
        AppError::Network("Could not reach Microsoft. Check your connection.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_folders_map_to_graph_names() {
        assert_eq!(graph_folder("inbox"), Some("inbox"));
        assert_eq!(graph_folder("sent"), Some("sentitems"));
        assert_eq!(graph_folder("trash"), Some("deleteditems"));
        assert_eq!(graph_folder("spam"), Some("junkemail"));
        assert_eq!(graph_folder("archive"), Some("archive"));
        assert_eq!(graph_folder("label"), None);
    }

    #[test]
    fn important_is_a_filter_over_every_folder() {
        let url = reqwest::Url::parse(&first_page_url("important", 25).expect("important url"))
            .expect("valid url");

        assert_eq!(url.path(), "/v1.0/me/messages");
        let filter = url
            .query_pairs()
            .find(|(key, _)| key == "$filter")
            .map(|(_, value)| value.into_owned());
        assert_eq!(filter.as_deref(), Some("importance eq 'high'"));
    }

    #[test]
    fn folder_names_fall_back_to_display_names() {
        let folder = Folder {
            id: "1".into(),
            display_name: Some("Sent Items".into()),
            well_known_name: None,
        };
        assert_eq!(folder_key(&folder), "sent");

        let folder = Folder {
            id: "2".into(),
            display_name: Some("Projects".into()),
            well_known_name: None,
        };
        assert_eq!(folder_key(&folder), "archive");
    }

    #[test]
    fn recipients_become_graph_addresses() {
        let parsed = recipients("a@example.com, b@example.com");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0]["emailAddress"]["address"], "a@example.com");
    }

    #[test]
    fn system_tokens_are_not_categories() {
        let changes = category_changes(&["STARRED", "Work"], &["INBOX"]);
        assert_eq!(changes, vec![("Work".to_string(), true)]);

        // IMPORTANT is Graph's `importance`, never a category name.
        let changes = category_changes(&["IMPORTANT"], &["IMPORTANT"]);
        assert!(changes.is_empty());
    }
}
