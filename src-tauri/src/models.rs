use serde::{Deserialize, Serialize};

/// An email account.
///
/// `id` is independent of the provider so several Gmail accounts can coexist.
/// `kind` selects the API; the visual brand (gmail / outlook / hotmail) is
/// derived by the frontend from `kind` plus the email domain.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub kind: String,
    pub email: String,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: String,
    pub unread: i64,
    pub needs_reconnect: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_error: Option<String>,
}

/// One action a message offers in its HTML: "Unsubscribe", "View in browser",
/// "Confirm address". The reading pane draws it as a real control instead of
/// leaving its label as dead text in the body.
///
/// Only links that look like buttons, or whose label is a known action, are
/// kept, so a footer full of inline links does not flood the pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailLink {
    pub label: String,
    pub url: String,
    /// True when the HTML marked the anchor as a button (role, class, or image).
    pub button: bool,
}

/// How a message asks to be unsubscribed from, from its `List-Unsubscribe`
/// headers (RFC 2369 / RFC 8058) or, failing that, its own unsubscribe link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unsubscribe {
    /// `one-click` (POST it in Rust), `browser` (open the page), or `mailto`.
    pub method: String,
    /// The https URL, or the address a mailto link points at.
    pub target: String,
}

/// What the native layer did with an unsubscribe request, so the reading pane
/// can report it or hand a mailto address to the composer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsubscribeResult {
    /// `one-click`, `browser`, or `mailto`.
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mailto: Option<String>,
}

/// The outcome of emptying a provider trash folder.
///
/// `failed` is non-zero when the provider refused some messages (for example a
/// message already removed elsewhere); the cache is refreshed either way.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyTrashResult {
    pub deleted: u32,
    pub failed: u32,
}

/// One sender rule, scoped to the account whose mail it hides.
///
/// `kind` is `address` or `domain`; `pattern` is lowercase and, for a domain,
/// has no leading `@`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedSender {
    pub id: String,
    pub account_id: String,
    pub kind: String,
    pub pattern: String,
    pub created_at: String,
}

/// What one block request did.
///
/// `blocked` counts the cached messages that rule now hides, `moved` the ones
/// the provider accepted into Spam, `failed` the refused ones that stay hidden
/// locally, and `pending` how many are still waiting for the next refresh.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BlockResult {
    pub blocked: usize,
    pub moved: usize,
    pub failed: usize,
    pub pending: usize,
}

/// A message summary shown in the list.
///
/// `id` is the provider message id (prefixed with the account id so several
/// accounts can share one table); the UI only treats it as an opaque string.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mail {
    pub id: String,
    pub account_id: String,
    pub sender: String,
    pub address: String,
    /// The `To` header, so a sent message can name its recipients.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recipients: String,
    pub initials: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    pub subject: String,
    pub preview: String,
    pub time: String,
    pub unread: bool,
    pub starred: bool,
    /// The provider's own importance signal (Gmail's `IMPORTANT` label, or
    /// Graph's `importance = high`), used by the inbox type views.
    pub important: bool,
    /// Derived from the account's sender rules; MailFlow hides this mail from
    /// the list and from Spam, and shows it under Blocked instead.
    pub blocked: bool,
    pub attachment: bool,
    /// Metadata for every attachment, so the reading pane can offer a download
    /// without another round trip. The bytes never live in the cache.
    pub attachments: Vec<AttachmentMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Provider label ids, so the UI can filter by user label without a request.
    pub label_ids: Vec<String>,
    pub folder: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Sanitized HTML for the reading pane. Never contains scripts, event
    /// handlers, forms, frames, or remote CSS; `body` stays the plain twin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
    /// Buttons and action links found in the message's HTML, drawn as controls.
    pub links: Vec<MailLink>,
    /// How this message asks to be unsubscribed from, when it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribe: Option<Unsubscribe>,
}

/// One attachment as the reading pane lists it.
///
/// `id` is the provider's own attachment id: Gmail's `attachmentId` or Graph's
/// attachment id. It is only meaningful together with the message id, and the
/// native layer checks that the pair belongs together before downloading.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentMeta {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
}

/// A user label shown as a sidebar group.
///
/// `id` is prefixed with the account id (like `Mail.id`) so labels from several
/// accounts cannot collide. `count` is the number of cached messages carrying
/// it, which is what the sidebar shows next to the name.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub id: String,
    pub account_id: String,
    pub provider_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub count: i64,
}

/// A message the user is about to send.
///
/// Only the content crosses the boundary: the Rust side builds the MIME message
/// so no field can inject a header. Attachments are file paths chosen by the
/// native picker; their bytes never pass through React.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingMail {
    pub account_id: String,
    pub to: String,
    #[serde(default)]
    pub cc: String,
    #[serde(default)]
    pub bcc: String,
    #[serde(default)]
    pub subject: String,
    pub body: String,
    /// Rich-text body from the composer; plain text is still sent alongside it.
    #[serde(default)]
    pub html: Option<String>,
    /// Absolute paths returned by `pick_attachments`.
    #[serde(default)]
    pub attachments: Vec<String>,
    /// Set when the composer is editing an existing draft.
    #[serde(default)]
    pub draft_message_id: Option<String>,
}

/// A browser installed on this machine, offered when adding an account.
///
/// Only the executable path is needed: MailFlow starts that browser with the
/// sign-in page, so the person can pick the browser that already holds the
/// Google account they want to connect.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserInfo {
    pub name: String,
    pub path: String,
}

/// One file chosen in the native picker.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    pub name: String,
    pub path: String,
    pub size: u64,
}

/// A finished, sanitized preview of one attachment.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentPreview {
    /// "image" | "pdf" | "text" | "markdown" | "office" | "archive" | "blocked" | "unsupported"
    pub kind: String,
    /// A complete HTML document, safe to put in a sandboxed iframe.
    pub html: String,
    /// A short human note (e.g. "Showing the first 30 of 120 pages."), if any.
    pub note: Option<String>,
}

/// What the composer needs to reopen a draft.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftDetails {
    pub draft_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    /// Plain-text body, so a draft always opens with its words even when the
    /// cached row is stale.
    pub body: String,
    /// Sanitized rich text, so the editor reopens with the draft's formatting.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub body_html: String,
}

/// The result of saving a draft, so the composer can keep updating the same one.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSaved {
    pub message_id: String,
    pub draft_id: String,
}

/// A running or finished archive job, so Settings can show progress.
///
/// `kind` is `messages`, `folder`, `rule`, `export`, or `verify`; `status` is
/// `running`, `done`, `cancelled`, or `failed`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJob {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub account_id: String,
    pub target: String,
    pub processed: i64,
    pub archived: i64,
    pub skipped: i64,
    pub current: String,
    pub started_at: String,
}

/// What Settings needs to describe the local backup.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveStatus {
    /// Absolute path of the archive root (database plus attachments).
    pub path: String,
    /// False when the folder is missing, read-only, or on a removed drive.
    pub available: bool,
    pub schema_version: i64,
    pub messages: i64,
    /// Attachments whose bytes are actually on disk.
    pub attachments: i64,
    pub stored_bytes: i64,
    pub max_attachment_mb: u32,
    pub last_run: Option<String>,
    pub last_error: Option<String>,
    pub job: Option<ArchiveJob>,
}

/// The options the backup section can change without moving the archive.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveOptions {
    /// Largest attachment saved to disk, in megabytes (1–500).
    pub max_attachment_mb: u32,
}

/// The id a started backup returns, so the interface can follow its progress.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJobStarted {
    pub job_id: String,
}

/// One archived message, as the inbox row badge reads it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveMark {
    /// `"<account_id>:<provider_message_id>"`, matching `Mail.id`.
    pub message_id: String,
    pub archived_at: String,
}

/// One archived message as the local archive browser lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedMessage {
    /// `"<account_id>:<provider_message_id>"`, the same shape as `Mail.id`.
    pub id: String,
    pub account_id: String,
    pub folder: String,
    pub sender: String,
    pub address: String,
    pub recipients: String,
    pub subject: String,
    pub preview: String,
    pub received_at: String,
    pub unread: bool,
    pub starred: bool,
    pub important: bool,
    pub attachment: bool,
    pub label_ids: Vec<String>,
    /// How the message entered the archive: `messages`, `folder`, or `rule`.
    pub source: String,
    pub archived_at: String,
}

/// One attachment of an archived message, including whether its bytes survived.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedAttachment {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub size: i64,
    /// `stored`, `metadata`, `too_large`, or `failed`.
    pub state: String,
}

/// Everything the reading pane needs for one saved copy.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedMessageDetail {
    pub message: ArchivedMessage,
    pub cc: String,
    pub rfc_message_id: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
    pub links: Vec<MailLink>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsubscribe: Option<Unsubscribe>,
    pub attachments: Vec<ArchivedAttachment>,
}

/// What emptying an account's archive removed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveDeleteResult {
    pub messages: i64,
    pub attachments: i64,
}

/// One sender rule, scoped to the account whose provider search it uses.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRule {
    pub id: String,
    pub account_id: String,
    pub pattern: String,
    pub last_run_at: Option<String>,
    pub archived: i64,
    pub last_error: Option<String>,
}

/// What one `.mbox` export wrote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveExport {
    pub path: String,
    pub messages: i64,
    pub attachments: i64,
    pub missing: i64,
    pub bytes: i64,
}

/// The progress an archive job pushes while it runs.
///
/// `error` is a non-fatal message for the current page, so one attachment that
/// disappeared does not hide the rest of the run.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveProgress {
    pub job_id: String,
    pub kind: String,
    pub target: String,
    pub processed: i64,
    pub archived: i64,
    pub skipped: i64,
    pub current: String,
    pub error: Option<String>,
}


/// The result of an integrity check.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveVerify {
    /// `"ok"` or `"damaged"`, from SQLite's own `integrity_check`.
    pub database: String,
    /// Stored rows whose file is absent or the wrong size.
    pub missing_files: i64,
    /// Files in `attachments/` that no row points at.
    pub orphan_files: i64,
    pub checked_at: String,
}

/// One send attempt and, when Gmail reports one, its delivery failure.
///
/// `status` is `pending` while the provider has not answered, `accepted` once
/// Gmail filed the copy in Sent, `failed` when the request itself was rejected,
/// and `bounced` when a DSN later named a recipient that could not be reached.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendReport {
    pub id: String,
    pub account_id: String,
    /// `"<account_id>:<provider_message_id>"`, matching `Mail.id`, when known.
    pub message_id: String,
    pub provider_id: String,
    pub thread_id: String,
    pub recipients: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub status: String,
    pub error: String,
    pub bounce_status: String,
    pub bounce_detail: String,
    pub bounce_recipients: String,
    /// The cached bounce message, so the report can open it.
    pub bounce_message_id: String,
    pub created_at: String,
    pub updated_at: String,
}

/// What the person chose about native Windows notifications.
///
/// The values live in the working database, not in React, because Rust decides
/// whether a sync may show a toast.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettings {
    pub desktop: bool,
    pub preview: bool,
    /// "inbox_spam" | "inbox" | "spam"
    pub scope: String,
    /// Whether MailFlow checks Inbox and Spam for new mail while idle.
    pub background: bool,
}
