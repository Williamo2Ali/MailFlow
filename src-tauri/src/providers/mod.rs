//! Provider adapters.
//!
//! Every API MailFlow reads (Gmail and Microsoft Graph) implements one trait,
//! so `sync` never branches on the provider name. The vocabulary here —
//! folders, messages, pages — is provider-neutral; each adapter only converts
//! its own wire format into it.

pub mod google;
pub mod mailbox;
pub mod microsoft;
pub mod mime;
pub mod mock;
pub mod text;

use std::future::Future;
use std::pin::Pin;

use serde::Deserialize;

use crate::error::AppError;
use crate::models::{MailLink, Unsubscribe};

/// A user-created tag, as a provider reports it.
///
/// Gmail calls these labels and gives each one an opaque id and a colour;
/// Microsoft calls them categories and uses the category name as the id. The
/// stored `Label` only cares about these four fields, so both fit here.
#[derive(Debug, Clone, Deserialize)]
pub struct RemoteLabel {
    pub id: String,
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub color: Option<LabelColor>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelColor {
    #[serde(default)]
    pub background_color: Option<String>,
}

impl RemoteLabel {
    pub fn is_user(&self) -> bool {
        self.kind == "user"
    }

    pub fn background(&self) -> Option<String> {
        self.color
            .as_ref()
            .and_then(|color| color.background_color.clone())
    }
}

/// The id pair a saved draft needs: providers disagree on whether the draft and
/// its message share one id, so both are carried explicitly.
pub struct DraftRef {
    pub draft_id: String,
    pub message_id: String,
}

/// The recipients and content a draft carries, used to reopen it in the composer.
///
/// `body_html` is sanitized exactly like a received message, because the
/// composer puts it back into its editor and could otherwise execute markup.
pub struct DraftHeaders {
    pub draft_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub body: String,
    pub body_html: String,
}

/// What a provider returned after accepting a message.
///
/// Gmail answers with the id of the copy it filed in Sent; Graph's `sendMail`
/// answers with nothing, so its id stays empty until the next Sent sync.
#[derive(Debug, Clone, Default)]
pub struct SendReceipt {
    pub provider_id: Option<String>,
    pub thread_id: Option<String>,
}

/// The delivery failure a bounce message reports.
///
/// Gmail delivers bounces as ordinary DSN messages (RFC 3464). The failed
/// recipients, the SMTP status, and the diagnostic line are read from that
/// message so the report can name what went wrong instead of only saying that
/// something did.
#[derive(Debug, Clone, Default)]
pub struct BounceInfo {
    pub recipients: String,
    pub status: String,
    pub detail: String,
}

/// An attachment that arrived with a message.
#[derive(Debug, Clone)]
pub struct FetchedAttachment {
    /// The provider's own attachment id, used only for the download request.
    pub provider_id: String,
    pub filename: String,
    pub mime_type: String,
    pub size: u64,
}

/// A message read from a provider and ready to be stored locally.
#[derive(Debug, Clone)]
pub struct FetchedMessage {
    pub provider_id: String,
    /// The RFC 5322 `Message-ID` header, when the provider reports one. The
    /// archive keeps it so an exported `.mbox` can thread messages.
    pub rfc_message_id: String,
    pub sender: String,
    pub address: String,
    /// The `To` header as the provider reported it, so a sent message can show
    /// who it went to instead of assuming it was addressed to the account owner.
    pub recipients: String,
    /// The `In-Reply-To` and `References` headers, which a DSN carries.
    pub in_reply_to: String,
    pub references: String,
    /// Present when this message is a delivery failure report.
    pub bounce: Option<BounceInfo>,
    pub initials: String,
    pub tone: String,
    pub subject: String,
    pub preview: String,
    pub received_at: String,
    pub unread: bool,
    pub starred: bool,
    /// The provider thinks this matters: Gmail's `IMPORTANT` label, or Graph's
    /// `importance = high`. Drives the "Important first" and "Priority" inbox
    /// types, so it travels with the message through every refresh.
    pub important: bool,
    pub has_attachments: bool,
    /// Readable text used for copying, saving, printing, and search.
    pub body: String,
    /// Sanitized HTML for the reading pane; empty when the message has no HTML.
    pub body_html: String,
    /// Buttons and action links the message's HTML offered, so the reading pane
    /// can draw them as controls instead of leaving their labels as dead text.
    pub links: Vec<MailLink>,
    /// How the message asks to be unsubscribed from, from its headers or HTML.
    pub unsubscribe: Option<Unsubscribe>,
    /// Metadata only; the bytes are fetched when the person downloads a file.
    pub attachments: Vec<FetchedAttachment>,
    /// The folder this message belongs to, derived by the adapter from the
    /// provider's own labels, never from the query that found it.
    pub folder: String,
    /// Every label Gmail reports for this message, including system labels.
    /// The stored copy lets the sidebar filter by user label without a request.
    pub label_ids: Vec<String>,
}

/// One file attached to an outgoing message.
///
/// The bytes are read in Rust from a path returned by the native picker, so
/// React never touches the file system.
pub struct OutgoingAttachment {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

/// One message ready to hand to a provider.
///
/// The content is validated in Rust before it reaches an adapter, and the
/// provider builds its own wire format from these fields. `from_name` and
/// `from_email` come from the stored account, never from the frontend.
pub struct OutgoingMessage<'a> {
    pub from_name: &'a str,
    pub from_email: &'a str,
    pub to: &'a str,
    pub cc: &'a str,
    pub bcc: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    /// Rich-text version; `body` is always sent as the plain-text alternative.
    pub html: Option<&'a str>,
    pub attachments: &'a [OutgoingAttachment],
}

/// One slice of a folder, plus the token that unlocks the next one.
#[derive(Debug, Clone)]
pub struct MessagePage {
    pub messages: Vec<FetchedMessage>,
    pub next_page_token: Option<String>,
}

/// The folders MailFlow can read, in sidebar order.
pub const FOLDERS: [&str; 8] = [
    "inbox",
    "starred",
    "important",
    "sent",
    "drafts",
    "archive",
    "spam",
    "trash",
];

pub fn is_supported_folder(folder: &str) -> bool {
    FOLDERS.contains(&folder)
}

/// Everything one page request needs, so a new provider never changes the
/// trait signature — only what it does with these fields.
pub struct PageRequest<'a> {
    pub http: &'a reqwest::Client,
    pub access_token: &'a str,
    pub folder: &'a str,
    pub limit: u32,
    /// `None` asks for the newest page; a stored cursor asks for the next one.
    pub cursor: Option<&'a str>,
    /// A provider search expression, used by sender rules. `None` is a plain
    /// folder listing, which must stay byte-for-byte the same as before.
    pub query: Option<&'a str>,
}

/// One API MailFlow can read mail from.
///
/// The future is boxed instead of written as `async fn` so the trait stays
/// object-safe: `sync` holds a `&dyn MailProvider` chosen by the stored
/// `provider_kind`, rather than matching on the provider name in every path.
pub trait MailProvider: Send + Sync {
    /// The folders this provider can actually fill.
    fn folders(&self) -> &'static [&'static str];

    fn fetch_folder<'a>(
        &'a self,
        request: PageRequest<'a>,
    ) -> Pin<Box<dyn Future<Output = Result<MessagePage, AppError>> + Send + 'a>>;
}

/// The adapter for a stored `provider_kind`.
///
/// `None` means this build cannot read that account: an unknown kind must leave
/// the account's cache alone rather than fail the whole list.
pub fn for_kind(kind: &str) -> Option<&'static dyn MailProvider> {
    match kind {
        "google" => Some(&google::Google),
        "microsoft" => Some(&microsoft::Microsoft),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_supported_provider_fills_only_known_folders() {
        for kind in ["google", "microsoft"] {
            let provider = for_kind(kind).expect("the provider is wired in");

            for folder in provider.folders() {
                assert!(
                    is_supported_folder(folder),
                    "{folder} is not a MailFlow folder"
                );
            }
        }
    }

    #[test]
    fn an_unknown_kind_is_left_alone() {
        // Sync must skip an account it cannot read instead of failing the list.
        assert!(for_kind("imap").is_none());
        assert!(for_kind("").is_none());
    }
}
