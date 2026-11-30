use base64::Engine;
use chrono::{Local, TimeZone, Utc};
use serde::Deserialize;

use crate::error::AppError;

use super::text::{
    decode_entities, decode_header, html_links, html_to_text, initials, looks_like_html,
    normalize_text, parse_from, parse_unsubscribe, preview, sanitize_html, tone,
};
use super::mime::{base64, base64_bytes, encoded_word, mailbox_header, normalize_newlines, wrap_base64};
use super::{
    BounceInfo, DraftHeaders, DraftRef, FetchedAttachment, FetchedMessage, MailProvider,
    MessagePage, OutgoingMessage, PageRequest, RemoteLabel, SendReceipt,
};

const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

/// Gmail's adapter. Stateless: the account, its token, and its cursor all
/// arrive with each request.
pub struct Google;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageList {
    #[serde(default)]
    messages: Option<Vec<MessageRef>>,
    /// Opaque token Gmail hands back for the next slice of the inbox.
    #[serde(default)]
    next_page_token: Option<String>,
}

impl MailProvider for Google {
    /// Gmail has a real system folder for every MailFlow folder, so the whole
    /// sidebar is available.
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

/// Maps a MailFlow folder to Gmail's filter for it.
///
/// Returns `None` for a folder MailFlow has no Gmail equivalent for (a label),
/// which keeps the request from silently falling back to the whole mailbox.
fn folder_filter(folder: &str) -> Option<(Option<&'static str>, Option<&'static str>)> {
    match folder {
        "inbox" => Some((Some("INBOX"), None)),
        "starred" => Some((Some("STARRED"), None)),
        "important" => Some((Some("IMPORTANT"), None)),
        "sent" => Some((Some("SENT"), None)),
        "drafts" => Some((Some("DRAFT"), None)),
        "spam" => Some((Some("SPAM"), None)),
        "trash" => Some((Some("TRASH"), None)),
        // Archive is everything that is not in a system folder.
        "archive" => Some((
            None,
            Some("-in:inbox -in:sent -in:drafts -in:spam -in:trash"),
        )),
        _ => None,
    }
}

#[derive(Deserialize)]
struct MessageRef {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: String,
    #[serde(default)]
    label_ids: Vec<String>,
    #[serde(default)]
    snippet: String,
    #[serde(default)]
    internal_date: Option<String>,
    #[serde(default)]
    payload: Option<Payload>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    headers: Vec<Header>,
    #[serde(default)]
    body: Option<Body>,
    #[serde(default)]
    parts: Vec<Payload>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Body {
    #[serde(default)]
    data: Option<String>,
    /// Present only on attachment parts; it is the key for the download call.
    #[serde(default)]
    attachment_id: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

/// Fetches one slice of one folder for one account.
///
/// Gmail returns the newest messages first and a `nextPageToken` for the rest,
/// so the first request carries no cursor and later ones carry the stored token.
async fn fetch_folder(request: PageRequest<'_>) -> Result<MessagePage, AppError> {
    let PageRequest {
        http,
        access_token,
        folder,
        limit,
        cursor: page_token,
        query,
    } = request;

    // A sender rule searches the whole mailbox; a folder crawl maps the folder
    // to Gmail's own filter. A folder MailFlow cannot name yields an empty page
    // rather than silently falling back to every message.
    let filter = if query.is_some() {
        Some((None, None))
    } else {
        folder_filter(folder)
    };
    let Some((label, folder_query)) = filter else {
        return Ok(MessagePage {
            messages: Vec::new(),
            next_page_token: None,
        });
    };

    let mut url = reqwest::Url::parse(&format!("{API}/messages"))
        .map_err(|_| AppError::State("Could not build the Gmail request.".into()))?;
    {
        let mut params = url.query_pairs_mut();
        match query {
            Some(query) => {
                params.append_pair("q", &format!("from:({query})"));
            }
            None => {
                if let Some(label) = label {
                    params.append_pair("labelIds", label);
                }
                if let Some(query) = folder_query {
                    params.append_pair("q", query);
                }
            }
        }
        params.append_pair("maxResults", &limit.to_string());
        if let Some(page_token) = page_token {
            params.append_pair("pageToken", page_token);
        }
    }

    let list: MessageList = get_json(http, url.as_str(), access_token).await?;

    let references = list.messages.unwrap_or_default();
    let requests = references.into_iter().map(|reference| {
        let client = http.clone();
        let token = access_token.to_string();
        let url = format!("{API}/messages/{}?format=full", reference.id);

        async move {
            let message: Message = get_json(&client, &url, &token).await?;
            Ok::<FetchedMessage, AppError>(convert(message))
        }
    });

    let results = futures::future::join_all(requests).await;
    let mut messages = Vec::with_capacity(results.len());
    for result in results {
        messages.push(result?);
    }

    Ok(MessagePage {
        messages,
        next_page_token: list.next_page_token.filter(|token| !token.is_empty()),
    })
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

/// Sends a JSON body with any method and reads the JSON answer.
///
/// Gmail's write endpoints answer with the updated resource, so the caller can
/// treat a successful parse as proof that the change reached the mailbox.
async fn send_json<T>(
    http: &reqwest::Client,
    method: reqwest::Method,
    url: &str,
    token: &str,
    body: &serde_json::Value,
) -> Result<T, AppError>
where
    T: for<'de> Deserialize<'de>,
{
    let response = http
        .request(method, url)
        .bearer_auth(token)
        .json(body)
        .send()
        .await
        .map_err(network)?;
    read_json(response).await
}

async fn read_json<T>(response: reqwest::Response) -> Result<T, AppError>
where
    T: for<'de> Deserialize<'de>,
{
    let status = response.status();

    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::ReconnectRequired);
    }

    let text = response.text().await.map_err(network)?;

    if !status.is_success() {
        return Err(gmail_error(status.as_u16(), &text));
    }

    serde_json::from_str(&text)
        .map_err(|_| AppError::OAuth("Gmail returned an unexpected response.".into()))
}

/// A Gmail label. Gmail calls tags "labels"; MailFlow shows the user's own ones
/// as sidebar groups, so system labels (INBOX, SENT, ...) are filtered out.
#[derive(Deserialize)]
struct LabelList {
    #[serde(default)]
    labels: Vec<RemoteLabel>,
}

/// Reads every label the account owns, keeping only the user-created ones.
pub async fn list_labels(
    http: &reqwest::Client,
    access_token: &str,
) -> Result<Vec<RemoteLabel>, AppError> {
    let list: LabelList = get_json(http, &format!("{API}/labels"), access_token).await?;
    Ok(list
        .labels
        .into_iter()
        .filter(RemoteLabel::is_user)
        .collect())
}

/// Creates a user label and returns it, including the id Gmail assigned.
pub async fn create_label(
    http: &reqwest::Client,
    access_token: &str,
    name: &str,
) -> Result<RemoteLabel, AppError> {
    let body = serde_json::json!({
        "name": name,
        "labelListVisibility": "labelShow",
        "messageListVisibility": "show",
    });

    send_json(
        http,
        reqwest::Method::POST,
        &format!("{API}/labels"),
        access_token,
        &body,
    )
    .await
}

/// Renames a label. MailFlow never deletes labels, so a mistake in Gmail cannot
/// be caused from here.
pub async fn rename_label(
    http: &reqwest::Client,
    access_token: &str,
    label_id: &str,
    name: &str,
) -> Result<RemoteLabel, AppError> {
    let body = serde_json::json!({ "name": name });

    send_json(
        http,
        reqwest::Method::PATCH,
        &format!("{API}/labels/{label_id}"),
        access_token,
        &body,
    )
    .await
}

/// Adds and removes labels on one message.
pub async fn modify_message(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
    add: &[&str],
    remove: &[&str],
) -> Result<(), AppError> {
    let body = serde_json::json!({
        "addLabelIds": add,
        "removeLabelIds": remove,
    });

    let _: serde_json::Value = send_json(
        http,
        reqwest::Method::POST,
        &format!("{API}/messages/{message_id}/modify"),
        access_token,
        &body,
    )
    .await?;

    Ok(())
}

/// Moves one message to Gmail's trash. Recoverable from Gmail itself.
pub async fn trash_message(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
) -> Result<(), AppError> {
    let _: serde_json::Value = send_json(
        http,
        reqwest::Method::POST,
        &format!("{API}/messages/{message_id}/trash"),
        access_token,
        &serde_json::json!({}),
    )
    .await?;

    Ok(())
}

/// Every message id currently in Gmail's Trash.
///
/// Emptying the trash needs the whole set, not the newest cached page, so this
/// walks Gmail's own pages of the `TRASH` label. Ids are cheap; message bodies
/// are never fetched here.
pub async fn trash_message_ids(
    http: &reqwest::Client,
    access_token: &str,
) -> Result<Vec<String>, AppError> {
    let mut ids = Vec::new();
    let mut page_token: Option<String> = None;

    loop {
        let mut url = reqwest::Url::parse(&format!("{API}/messages"))
            .map_err(|_| AppError::State("Could not build the Gmail request.".into()))?;
        {
            let mut params = url.query_pairs_mut();
            params.append_pair("labelIds", "TRASH");
            params.append_pair("maxResults", "500");
            if let Some(token) = &page_token {
                params.append_pair("pageToken", token);
            }
        }

        let list: MessageList = get_json(http, url.as_str(), access_token).await?;
        ids.extend(list.messages.unwrap_or_default().into_iter().map(|item| item.id));

        match list.next_page_token.filter(|token| !token.is_empty()) {
            Some(next) => page_token = Some(next),
            None => break,
        }
    }

    Ok(ids)
}

/// Deletes messages for good through Gmail's batch endpoint (1000 ids a call).
///
/// Unlike `trash_message`, there is no recovery after this. The caller asks the
/// person first, and only reaches it from the Trash folder.
pub async fn delete_messages_forever(
    http: &reqwest::Client,
    access_token: &str,
    ids: &[String],
) -> Result<u32, AppError> {
    let mut deleted = 0;

    for chunk in ids.chunks(1000) {
        let response = http
            .post(format!("{API}/messages/batchDelete"))
            .bearer_auth(access_token)
            .json(&serde_json::json!({ "ids": chunk }))
            .send()
            .await
            .map_err(network)?;

        let status = response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AppError::ReconnectRequired);
        }
        if !status.is_success() {
            let text = response.text().await.map_err(network)?;
            return Err(gmail_error(status.as_u16(), &text));
        }

        deleted += chunk.len() as u32;
    }

    Ok(deleted)
}

/// Deletes one message for good. There is no recovery after this.
///
/// A message Gmail already removed counts as success: the caller's goal is that
/// it no longer exists.
pub async fn delete_message_forever(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
) -> Result<(), AppError> {
    let response = http
        .delete(format!("{API}/messages/{message_id}"))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(network)?;

    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::ReconnectRequired);
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(());
    }
    if !status.is_success() {
        let text = response.text().await.map_err(network)?;
        return Err(gmail_error(status.as_u16(), &text));
    }

    Ok(())
}

/// Fetches one attachment's bytes.
///
/// Gmail answers with the file base64url-encoded; the caller writes the decoded
/// bytes straight to disk.
pub async fn download_attachment(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
    attachment_id: &str,
) -> Result<Vec<u8>, AppError> {
    let body: Body = get_json(
        http,
        &format!("{API}/messages/{message_id}/attachments/{attachment_id}"),
        access_token,
    )
    .await?;

    let data = body
        .data
        .ok_or_else(|| AppError::State("Gmail returned an empty attachment.".into()))?;
    let cleaned: String = data
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let trimmed = cleaned.trim_end_matches('=');

    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(&cleaned))
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&cleaned))
        .map_err(|_| AppError::State("Gmail returned an unreadable attachment.".into()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentMessage {
    id: String,
    #[serde(default)]
    thread_id: Option<String>,
}

#[derive(Deserialize)]
struct DraftMessageRef {
    id: String,
}

#[derive(Deserialize)]
struct DraftResponse {
    id: String,
    #[serde(default)]
    message: Option<DraftMessageRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftList {
    #[serde(default)]
    drafts: Vec<DraftEntry>,
}

#[derive(Deserialize)]
struct DraftEntry {
    id: String,
    #[serde(default)]
    message: Option<DraftMessageRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftFull {
    #[serde(default)]
    message: Option<Message>,
}

/// Sends one message and returns Gmail's id for the sent copy.
///
/// The MIME body is built here rather than in the frontend so no untrusted
/// string can inject a header.
pub async fn send_message(
    http: &reqwest::Client,
    access_token: &str,
    message: &OutgoingMessage<'_>,
) -> Result<SendReceipt, AppError> {
    let raw = encode_message(message);
    let sent: SentMessage = send_json(
        http,
        reqwest::Method::POST,
        &format!("{API}/messages/send"),
        access_token,
        &serde_json::json!({ "raw": raw }),
    )
    .await?;

    Ok(SendReceipt {
        provider_id: Some(sent.id),
        thread_id: sent.thread_id,
    })
}

/// Creates a Gmail draft and returns both ids.
pub async fn create_draft(
    http: &reqwest::Client,
    access_token: &str,
    message: &OutgoingMessage<'_>,
) -> Result<DraftRef, AppError> {
    let raw = encode_message(message);
    let draft: DraftResponse = send_json(
        http,
        reqwest::Method::POST,
        &format!("{API}/drafts"),
        access_token,
        &serde_json::json!({ "message": { "raw": raw } }),
    )
    .await?;

    Ok(DraftRef {
        draft_id: draft.id,
        message_id: draft.message.map(|message| message.id).unwrap_or_default(),
    })
}

/// Replaces the contents of an existing draft.
pub async fn update_draft(
    http: &reqwest::Client,
    access_token: &str,
    draft_id: &str,
    message: &OutgoingMessage<'_>,
) -> Result<(), AppError> {
    let raw = encode_message(message);
    let _: serde_json::Value = send_json(
        http,
        reqwest::Method::PUT,
        &format!("{API}/drafts/{draft_id}"),
        access_token,
        &serde_json::json!({ "id": draft_id, "message": { "raw": raw } }),
    )
    .await?;

    Ok(())
}

/// Sends an existing draft, which also removes it from Drafts.
pub async fn send_draft(
    http: &reqwest::Client,
    access_token: &str,
    draft_id: &str,
) -> Result<SendReceipt, AppError> {
    let sent: SentMessage = send_json(
        http,
        reqwest::Method::POST,
        &format!("{API}/drafts/send"),
        access_token,
        &serde_json::json!({ "id": draft_id }),
    )
    .await?;

    Ok(SendReceipt {
        provider_id: Some(sent.id),
        thread_id: sent.thread_id,
    })
}

/// Reads the `Message-ID` Gmail assigned to a sent message.
///
/// A bounce report refers back to this exact id, so storing it is what lets a
/// DSN be matched to the message that caused it.
pub async fn rfc_message_id(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
) -> Result<String, AppError> {
    let message: Message = get_json(
        http,
        &format!("{API}/messages/{message_id}?format=metadata&metadataHeaders=Message-ID"),
        access_token,
    )
    .await?;

    let headers = message
        .payload
        .as_ref()
        .map(|payload| payload.headers.as_slice())
        .unwrap_or(&[]);

    Ok(header(headers, "Message-ID").unwrap_or_default())
}

/// Finds the draft id that holds a given message.
///
/// Gmail keeps a separate id for the draft and for its message, so the two must
/// be matched before a draft can be updated or sent.
pub async fn find_draft(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
) -> Result<Option<String>, AppError> {
    let list: DraftList =
        get_json(http, &format!("{API}/drafts?maxResults=500"), access_token).await?;

    Ok(list
        .drafts
        .into_iter()
        .find(|draft| {
            draft
                .message
                .as_ref()
                .is_some_and(|message| message.id == message_id)
        })
        .map(|draft| draft.id))
}

/// Reads a draft's recipients and content, for drafts created outside MailFlow.
pub async fn draft_details(
    http: &reqwest::Client,
    access_token: &str,
    message_id: &str,
) -> Result<Option<DraftHeaders>, AppError> {
    let Some(draft_id) = find_draft(http, access_token, message_id).await? else {
        return Ok(None);
    };

    Ok(Some(draft_by_id(http, access_token, &draft_id).await?))
}

/// Reads one draft by its own id, without walking the draft list.
///
/// MailFlow keeps that id in `draft_meta`, so reopening a saved draft needs one
/// request and still works when the mailbox holds more drafts than `find_draft`
/// asks for.
pub async fn draft_by_id(
    http: &reqwest::Client,
    access_token: &str,
    draft_id: &str,
) -> Result<DraftHeaders, AppError> {
    let detail: DraftFull = get_json(
        http,
        &format!("{API}/drafts/{draft_id}?format=full"),
        access_token,
    )
    .await?;

    let message = detail.message;
    let payload = message.as_ref().and_then(|message| message.payload.as_ref());
    let headers = payload.map(|payload| payload.headers.as_slice()).unwrap_or(&[]);
    // Same reader as received mail, so the composer reopens exactly the text
    // and formatting a reading pane would show.
    let (body, html) = payload.map(body_parts).unwrap_or_default();

    Ok(DraftHeaders {
        draft_id: draft_id.to_string(),
        to: header(headers, "To").unwrap_or_default(),
        cc: header(headers, "Cc").unwrap_or_default(),
        bcc: header(headers, "Bcc").unwrap_or_default(),
        body,
        body_html: sanitize_html(&html),
    })
}

/// Builds an RFC 2822 message and base64url-encodes it for Gmail's `raw`.
///
/// Every part is base64 so Arabic, emoji, and every other script survive
/// without quoted-printable guesswork, and a rich-text body is sent as a
/// multipart/alternative next to its plain-text twin.
fn encode_message(message: &OutgoingMessage<'_>) -> String {
    let mut raw = String::new();
    raw.push_str(&format!(
        "From: {}\r\n",
        mailbox_header(message.from_name, message.from_email)
    ));
    raw.push_str(&format!("To: {}\r\n", message.to));
    if !message.cc.trim().is_empty() {
        raw.push_str(&format!("Cc: {}\r\n", message.cc));
    }
    if !message.bcc.trim().is_empty() {
        raw.push_str(&format!("Bcc: {}\r\n", message.bcc));
    }
    raw.push_str(&format!("Subject: {}\r\n", encoded_word(message.subject)));
    raw.push_str(&format!("Date: {}\r\n", Local::now().to_rfc2822()));
    raw.push_str("MIME-Version: 1.0\r\n");

    let text = normalize_newlines(message.body);
    let html = message.html.map(normalize_newlines);

    if message.attachments.is_empty() {
        match html {
            Some(html) => {
                let boundary = "mailflow-alt";
                raw.push_str(&format!(
                    "Content-Type: multipart/alternative; boundary=\"{boundary}\"\r\n\r\n"
                ));
                push_text_part(&mut raw, boundary, "text/plain; charset=\"UTF-8\"", &text);
                push_text_part(&mut raw, boundary, "text/html; charset=\"UTF-8\"", &html);
                raw.push_str(&format!("--{boundary}--\r\n"));
            }
            None => {
                raw.push_str("Content-Type: text/plain; charset=\"UTF-8\"\r\n");
                raw.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
                raw.push_str(&wrap_base64(&base64(&text)));
            }
        }
    } else {
        let mixed = "mailflow-mixed";
        raw.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"{mixed}\"\r\n\r\n"
        ));

        raw.push_str(&format!("--{mixed}\r\n"));
        match html {
            Some(html) => {
                let alt = "mailflow-alt";
                raw.push_str(&format!(
                    "Content-Type: multipart/alternative; boundary=\"{alt}\"\r\n\r\n"
                ));
                push_text_part(&mut raw, alt, "text/plain; charset=\"UTF-8\"", &text);
                push_text_part(&mut raw, alt, "text/html; charset=\"UTF-8\"", &html);
                raw.push_str(&format!("--{alt}--\r\n"));
            }
            None => {
                raw.push_str("Content-Type: text/plain; charset=\"UTF-8\"\r\n");
                raw.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
                raw.push_str(&wrap_base64(&base64(&text)));
            }
        }

        for attachment in message.attachments {
            raw.push_str(&format!("--{mixed}\r\n"));
            raw.push_str(&format!(
                "Content-Type: {}; name=\"{}\"\r\n",
                attachment.mime_type,
                encoded_word(&attachment.name)
            ));
            raw.push_str(&format!(
                "Content-Disposition: attachment; filename=\"{}\"\r\n",
                encoded_word(&attachment.name)
            ));
            raw.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
            raw.push_str(&wrap_base64(&base64_bytes(&attachment.bytes)));
            raw.push_str("\r\n");
        }

        raw.push_str(&format!("--{mixed}--\r\n"));
    }

    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw.as_bytes())
}

fn push_text_part(raw: &mut String, boundary: &str, content_type: &str, body: &str) {
    raw.push_str(&format!("--{boundary}\r\n"));
    raw.push_str(&format!("Content-Type: {content_type}\r\n"));
    raw.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    raw.push_str(&wrap_base64(&base64(body)));
}

/// Turns Google's error body into a sentence a person can act on.
///
/// A bare "status 403" hides the difference between a disabled API, a missing
/// permission, and a rate limit, which are three unrelated fixes.
fn gmail_error(code: u16, body: &str) -> AppError {
    #[derive(Deserialize)]
    struct Envelope {
        error: Option<Detail>,
    }

    #[derive(Deserialize)]
    struct Detail {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        errors: Vec<Cause>,
    }

    #[derive(Deserialize)]
    struct Cause {
        #[serde(default)]
        reason: Option<String>,
    }

    let parsed = serde_json::from_str::<Envelope>(body)
        .ok()
        .and_then(|e| e.error);

    let Some(detail) = parsed else {
        return AppError::OAuth(format!("Gmail returned status {code}."));
    };

    let reason = detail
        .errors
        .iter()
        .find_map(|cause| cause.reason.clone())
        .unwrap_or_default();
    let message = detail.message.unwrap_or_default();

    let text = match reason.as_str() {
        "accessNotConfigured" => {
            "The Gmail API is not enabled for this Google Cloud project.".to_string()
        }
        "insufficientPermissions" | "forbidden" => {
            "Gmail refused the request: this account is missing the Gmail permission. Reconnect and keep every permission checked."
                .to_string()
        }
        "rateLimitExceeded" | "userRateLimitExceeded" => {
            "Gmail is limiting requests right now. Try again in a minute.".to_string()
        }
        "backendError" => "Gmail had a temporary problem. Try again in a moment.".to_string(),
        _ if !message.is_empty() => message,
        _ => format!("Gmail returned status {code}."),
    };

    AppError::OAuth(text)
}

fn network(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::Network("Gmail took too long to answer.".into())
    } else {
        AppError::Network("Could not reach Gmail. Check your connection.".into())
    }
}

fn convert(message: Message) -> FetchedMessage {
    let headers = message
        .payload
        .as_ref()
        .map(|payload| payload.headers.as_slice())
        .unwrap_or(&[]);

    let from = header(headers, "From").unwrap_or_default();
    let (sender, address) = parse_from(&from);
    let rfc_message_id = header(headers, "Message-ID").unwrap_or_default();
    let recipients = header(headers, "To").unwrap_or_default();
    let subject = header(headers, "Subject").unwrap_or_else(|| "(no subject)".into());
    let in_reply_to = header(headers, "In-Reply-To").unwrap_or_default();
    let references = header(headers, "References").unwrap_or_default();
    let bounce = message
        .payload
        .as_ref()
        .and_then(|payload| bounce_info(payload, headers));

    let (body, html) = message.payload.as_ref().map(body_parts).unwrap_or_default();

    // `List-Unsubscribe` is the sender's official way to offer an unsubscribe
    // (RFC 2369 / RFC 8058); a link in the HTML is the fallback.
    let found = html_links(&html);
    let unsubscribe = header(headers, "List-Unsubscribe")
        .and_then(|value| {
            let one_click = header(headers, "List-Unsubscribe-Post")
                .is_some_and(|post| post.to_ascii_lowercase().contains("one-click"));
            parse_unsubscribe(&value, one_click)
        })
        .or(found.unsubscribe);

    let received_at = message
        .internal_date
        .as_deref()
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|millis| Utc.timestamp_millis_opt(millis).single())
        .map(|moment| moment.with_timezone(&Local).to_rfc3339())
        .unwrap_or_else(|| Local::now().to_rfc3339());

    let unread = message.label_ids.iter().any(|label| label == "UNREAD");
    let starred = message.label_ids.iter().any(|label| label == "STARRED");
    let important = message.label_ids.iter().any(|label| label == "IMPORTANT");
    let folder = folder_of(&message.label_ids);

    let mut attachments = Vec::new();
    if let Some(payload) = message.payload.as_ref() {
        collect_attachments(payload, &mut attachments);
    }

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
        preview: preview(&message.snippet),
        received_at,
        unread,
        starred,
        important,
        has_attachments: !attachments.is_empty(),
        body,
        body_html: sanitize_html(&html),
        links: found.links,
        unsubscribe,
        attachments,
        folder,
        label_ids: message.label_ids,
    }
}

/// Reads a delivery failure report (RFC 3464) from a bounce message.
///
/// Gmail's bounce is a `multipart/report` whose `message/delivery-status` part
/// names the failed recipient, the SMTP status, and the diagnostic line. The
/// `X-Failed-Recipients` header is the fallback when that part cannot be read.
fn bounce_info(payload: &Payload, headers: &[Header]) -> Option<BounceInfo> {
    let mut blocks = Vec::new();
    collect_delivery_status(payload, &mut blocks);

    let failed_header = header(headers, "X-Failed-Recipients").unwrap_or_default();
    let parsed = parse_delivery_status(&blocks.join("\n\n"));

    if parsed.recipients.is_empty() && failed_header.trim().is_empty() {
        return None;
    }

    Some(BounceInfo {
        recipients: if parsed.recipients.is_empty() {
            failed_header
        } else {
            parsed.recipients
        },
        status: parsed.status,
        detail: parsed.detail,
    })
}

fn collect_delivery_status(payload: &Payload, blocks: &mut Vec<String>) {
    if payload
        .mime_type
        .eq_ignore_ascii_case("message/delivery-status")
    {
        if let Some(decoded) = payload
            .body
            .as_ref()
            .and_then(|body| body.data.as_deref())
            .and_then(decode_data)
        {
            blocks.push(decoded);
        }
    }

    for part in &payload.parts {
        collect_delivery_status(part, blocks);
    }
}

#[derive(Default)]
struct DeliveryStatus {
    recipients: String,
    status: String,
    detail: String,
}

/// Parses the per-recipient blocks of a `message/delivery-status` part.
///
/// A report can cover several recipients, and only the failed ones matter here;
/// a block that says `Action: delayed` or `Action: delivered` is skipped.
fn parse_delivery_status(text: &str) -> DeliveryStatus {
    let normalized = text.replace("\r\n", "\n");
    let mut result = DeliveryStatus::default();
    let mut recipients: Vec<String> = Vec::new();

    for block in normalized.split("\n\n") {
        let mut action = String::new();
        let mut status = String::new();
        let mut detail = String::new();
        let mut recipient = String::new();

        for line in block.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();

            match key.trim().to_ascii_lowercase().as_str() {
                "final-recipient" => {
                    recipient = value
                        .split_once(';')
                        .map(|(_, address)| address.trim())
                        .unwrap_or(value)
                        .to_string();
                }
                "action" => action = value.to_string(),
                "status" => status = value.to_string(),
                "diagnostic-code" => {
                    detail = value
                        .split_once(';')
                        .map(|(_, detail)| detail.trim())
                        .unwrap_or(value)
                        .to_string();
                }
                _ => {}
            }
        }

        if !action.is_empty() && !action.eq_ignore_ascii_case("failed") {
            continue;
        }

        if !recipient.is_empty()
            && !recipients
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&recipient))
        {
            recipients.push(recipient);
        }
        if result.status.is_empty() {
            result.status = status;
        }
        if result.detail.is_empty() {
            result.detail = detail;
        }
    }

    result.recipients = recipients.join(", ");
    result
}

/// Places a message in the one system folder its labels point at.
///
/// Gmail messages can carry several labels, so the stored folder must come
/// from the labels — not from the query that happened to find the message.
fn folder_of(labels: &[String]) -> String {
    let has = |name: &str| labels.iter().any(|label| label == name);

    if has("DRAFT") {
        "drafts".into()
    } else if has("SENT") {
        "sent".into()
    } else if has("SPAM") {
        "spam".into()
    } else if has("TRASH") {
        "trash".into()
    } else if has("INBOX") {
        "inbox".into()
    } else {
        "archive".into()
    }
}

fn header<'a>(headers: &'a [Header], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| decode_header(&header.value))
}

/// Collects every part Gmail marked as a file, at any nesting depth.
///
/// A MIME part is an attachment when it has a filename; inline images without
/// one are part of the body and are not offered as downloads.
fn collect_attachments(payload: &Payload, attachments: &mut Vec<FetchedAttachment>) {
    if !payload.filename.is_empty() {
        if let Some(id) = payload
            .body
            .as_ref()
            .and_then(|body| body.attachment_id.as_deref())
        {
            attachments.push(FetchedAttachment {
                provider_id: id.to_string(),
                filename: decode_header(&payload.filename),
                mime_type: payload.mime_type.clone(),
                size: payload
                    .body
                    .as_ref()
                    .and_then(|body| body.size)
                    .unwrap_or(0),
            });
        }
    }

    for part in &payload.parts {
        collect_attachments(part, attachments);
    }
}

/// The stored text and the raw HTML it was reduced from.
///
/// The text is what the reading pane shows and copies; the HTML is only scanned
/// for the buttons and links it promised, never rendered.
fn body_parts(payload: &Payload) -> (String, String) {
    let mut plain = String::new();
    let mut html = String::new();
    collect_bodies(payload, &mut plain, &mut html);

    // A `text/plain` part is usually the readable twin of the HTML, but some
    // senders put the HTML document there by mistake. If it looks like markup,
    // treat it as the HTML source so tags never reach the reading pane and its
    // buttons and links can still be extracted.
    if looks_like_html(&plain) {
        if html.trim().is_empty() {
            html = if plain.contains('<') {
                plain.clone()
            } else {
                decode_entities(&plain)
            };
        }
        plain.clear();
    }

    let text = if !plain.trim().is_empty() {
        plain
    } else {
        html_to_text(&html)
    };

    (normalize_text(&text), html)
}

fn collect_bodies(payload: &Payload, plain: &mut String, html: &mut String) {
    if let Some(data) = payload.body.as_ref().and_then(|body| body.data.as_deref()) {
        if let Some(decoded) = decode_data(data) {
            let mime = payload.mime_type.to_ascii_lowercase();

            if mime.starts_with("text/plain") {
                plain.push_str(&decoded);
                plain.push('\n');
            } else if mime.starts_with("text/html") {
                html.push_str(&decoded);
                html.push('\n');
            }
        }
    }

    for part in &payload.parts {
        collect_bodies(part, plain, html);
    }
}

fn decode_data(data: &str) -> Option<String> {
    let cleaned: String = data
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let bytes = base64::engine::general_purpose::URL_SAFE
        .decode(&cleaned)
        .or_else(|_| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(cleaned.trim_end_matches('='))
        })
        .ok()?;

    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{
        collect_attachments, encode_message, folder_filter, folder_of, OutgoingMessage, Payload,
    };

    use base64::Engine;

    fn labels(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn a_draft_keeps_its_rich_text_twin() {
        // Saving a draft must not flatten it: the composer's HTML has to reach
        // the provider as a real text/html part, or reopening it loses every
        // bold, list, and link.
        let message = OutgoingMessage {
            from_name: "Sara",
            from_email: "sara@example.com",
            to: "omar@example.com",
            cc: "",
            bcc: "",
            subject: "Hello",
            body: "Hello there",
            html: Some("<div>Hello <b>there</b></div>"),
            attachments: &[],
        };

        let raw = encode_message(&message);
        let decoded = String::from_utf8(
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(raw)
                .expect("base64url"),
        )
        .expect("utf8");

        assert!(decoded.contains("multipart/alternative"));
        let html_part = decoded
            .split("text/html; charset=\"UTF-8\"")
            .nth(1)
            .expect("a text/html part");
        let encoded = html_part.split("\r\n\r\n").nth(1).expect("part body");
        let encoded = encoded.split("\r\n--").next().expect("part end");
        let html = String::from_utf8(
            base64::engine::general_purpose::STANDARD
                .decode(encoded.replace("\r\n", ""))
                .expect("base64"),
        )
        .expect("utf8");

        assert!(html.contains("<b>there</b>"));
    }

    #[test]
    fn important_is_a_gmail_label_view() {
        assert_eq!(folder_filter("important"), Some((Some("IMPORTANT"), None)));
        assert_eq!(folder_filter("starred"), Some((Some("STARRED"), None)));
    }

    #[test]
    fn user_labels_never_change_the_system_folder() {
        assert_eq!(folder_of(&labels(&["INBOX", "UNREAD", "Label_1"])), "inbox");
        assert_eq!(folder_of(&labels(&["SENT", "Label_1"])), "sent");
        assert_eq!(folder_of(&labels(&["Label_1"])), "archive");
    }

    #[test]
    fn system_labels_follow_a_fixed_priority() {
        assert_eq!(folder_of(&labels(&["INBOX", "STARRED"])), "inbox");
        assert_eq!(folder_of(&labels(&["TRASH", "INBOX"])), "trash");
        assert_eq!(folder_of(&labels(&["SENT", "INBOX"])), "sent");
        assert_eq!(folder_of(&labels(&["DRAFT", "SENT"])), "drafts");
    }

    #[test]
    fn gmail_attachment_ids_are_read_from_camel_case() {
        // Gmail names the download key `attachmentId`; a missing rename here
        // makes every message look attachment-free.
        let json = r#"{
            "mimeType": "multipart/mixed",
            "filename": "",
            "parts": [
                {
                    "mimeType": "text/plain",
                    "filename": "",
                    "body": { "data": "aGVsbG8=", "size": 5 }
                },
                {
                    "mimeType": "application/pdf",
                    "filename": "Report.pdf",
                    "body": { "attachmentId": "ANGjdJ-abc", "size": 2048 }
                }
            ]
        }"#;

        let payload: Payload = serde_json::from_str(json).expect("payload");
        let mut attachments = Vec::new();
        collect_attachments(&payload, &mut attachments);

        assert_eq!(attachments.len(), 1);
        assert_eq!(attachments[0].provider_id, "ANGjdJ-abc");
        assert_eq!(attachments[0].filename, "Report.pdf");
        assert_eq!(attachments[0].mime_type, "application/pdf");
        assert_eq!(attachments[0].size, 2048);
    }
}
