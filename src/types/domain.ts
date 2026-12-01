/**
 * Shared domain types for MailFlow.
 *
 * These types are the contract between the React presentation layer, the
 * frontend service layer, and (once implemented) the Rust/Tauri commands.
 * Keep them provider-neutral: provider-specific shapes belong in adapters.
 */

/** Which official API an account talks to. */
export type ProviderKind = "google" | "microsoft";

/**
 * Visual identity of an account (icon + label only).
 * Several brands share one ProviderKind: outlook.com and hotmail.com are both
 * "microsoft" accounts but keep their own icons.
 */
export type ProviderBrand = "gmail" | "outlook" | "hotmail" | "microsoft";

export type AccountType = "personal" | "work";

export type Account = {
  /** Stable identity. Independent of provider, so several Gmail accounts can coexist. */
  id: string;
  kind: ProviderKind;
  email: string;
  /** Provider display name, e.g. "Gmail" or "Outlook". */
  name: string;
  type: AccountType;
  unread: number;
  /** True when the stored token was revoked or expired and sign-in must run again. */
  needsReconnect: boolean;
  /** Last background sync failure, shown so an empty inbox is never a mystery. */
  syncError?: string;
};

export type MailFolder = "inbox" | "sent" | "drafts" | "spam" | "trash" | "archive";

/** One user label (Gmail's word for a tag) shown as a sidebar group. */
export type Label = {
  /** `"<account_id>:<provider_label_id>"`, opaque to the UI. */
  id: string;
  accountId: string;
  providerId: string;
  name: string;
  /** Gmail's background colour, e.g. "#f6c026". */
  color?: string;
  /** Cached messages carrying this label. */
  count: number;
};

/** The changes the reading pane and the bulk toolbar can request. */
export type MessageAction =
  | "star"
  | "unstar"
  | "important"
  | "unimportant"
  | "read"
  | "unread"
  | "archive"
  | "trash"
  | "spam";

/** A browser installed on this machine, offered when adding an account. */
export type BrowserInfo = {
  name: string;
  path: string;
};

/** One file chosen in the native picker. */
export type AttachmentInfo = {
  name: string;
  path: string;
  /** Size in bytes, as reported by the file system. */
  size: number;
};

/** One attachment as the reading pane lists it. */
export type AttachmentMeta = {
  /** The provider's own attachment id, only meaningful with the message id. */
  id: string;
  name: string;
  mimeType: string;
  /** Size in bytes, as the provider reported it. */
  size: number;
};

/** A finished preview built in Rust. `html` is a complete sanitized document. */
export type AttachmentPreview = {
  kind: "image" | "pdf" | "text" | "markdown" | "office" | "archive" | "blocked" | "unsupported";
  html: string;
  note: string | null;
};

/** What the composer needs to reopen a saved draft. */
export type DraftDetails = {
  draftId: string;
  to: string;
  cc: string;
  bcc: string;
  /** Plain-text body, present for drafts the native layer reads from a provider. */
  body?: string;
  /** Sanitized rich text, so reopening keeps the draft's formatting. */
  bodyHtml?: string;
};

/** The ids Gmail assigned to a saved draft. */
export type DraftSaved = {
  /** Cached message id, `"<account_id>:<provider_message_id>"`. */
  messageId: string;
  draftId: string;
};

/**
 * How a send ended.
 *
 * `pending` is a send whose provider answer has not arrived (or was
 * interrupted); `accepted` means Gmail took the message and filed it in Sent;
 * `failed` means the request itself was rejected; `bounced` means a delivery
 * failure report later named a recipient that could not be reached.
 */
export type SendStatus = "pending" | "accepted" | "failed" | "bounced";

/** One send attempt, with the delivery failure Gmail reported when there is one. */
export type SendReport = {
  id: string;
  accountId: string;
  /** Cached message id, when the provider returned one. */
  messageId: string;
  providerId: string;
  threadId: string;
  recipients: string;
  cc: string;
  bcc: string;
  subject: string;
  status: SendStatus;
  error: string;
  bounceStatus: string;
  bounceDetail: string;
  bounceRecipients: string;
  /** The cached bounce message, so the report can open it. */
  bounceMessageId: string;
  createdAt: string;
  updatedAt: string;
};

/**
 * A message the user is about to send.
 *
 * Only content crosses the service boundary: the native layer builds the MIME
 * message so no field can inject a header. Attachments are file paths chosen
 * with the native picker; their bytes never pass through React.
 */
export type OutgoingMail = {
  accountId: string;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  body: string;
  /** Rich-text body; the plain `body` is always sent alongside it. */
  html?: string;
  /** Absolute paths returned by `pickAttachments`. */
  attachments?: string[];
  /** Set when the composer is editing a draft that already exists in Gmail. */
  draftMessageId?: string;
};

/** One action a message's HTML offered, drawn as a real control. */
export type MailLink = {
  label: string;
  url: string;
  /** True when the HTML marked the anchor as a button. */
  button: boolean;
};

/** How a message asks to be unsubscribed from. */
export type Unsubscribe = {
  /** `one-click` is POSTed in Rust, `browser` opens a page, `mailto` is a reply. */
  method: "one-click" | "browser" | "mailto";
  /** The https URL, or the address a mailto target points at. */
  target: string;
};

/** What the native layer did with an unsubscribe request. */
export type UnsubscribeResult = {
  method: "one-click" | "browser" | "mailto";
  /** Present when the person must send the unsubscribe mail themselves. */
  mailto?: string;
};

/** How many messages a permanent delete or an empty-trash call removed. */
export type DeleteResult = {
  deleted: number;
  /** Messages the provider refused; they stay in the cache. */
  failed: number;
};

/** One sender rule, scoped to the account whose mail it hides. */
export type BlockedSender = {
  id: string;
  accountId: string;
  /** `address` hides one sender; `domain` hides every sender at that domain. */
  kind: "address" | "domain";
  /** Lowercase; a domain has no leading `@`. */
  pattern: string;
  createdAt: string;
};

/**
 * What one block request did.
 *
 * `blocked` counts cached messages the new rule hides, `moved` the ones the
 * provider accepted into Spam, `failed` the refused ones that stay hidden
 * locally, and `pending` how many still wait for the next refresh.
 */
export type BlockResult = {
  blocked: number;
  moved: number;
  failed: number;
  pending: number;
};

export type Mail = {
  /** Provider message id, opaque to the UI. */
  id: string;
  /** Which account received this message. Replaces the old `provider` field. */
  accountId: string;
  sender: string;
  address: string;
  /** The `To` header, so a sent message can name who it went to. */
  recipients?: string;
  initials: string;
  avatar?: string;
  tone?: string;
  subject: string;
  preview: string;
  time: string;
  unread: boolean;
  starred: boolean;
  /** The provider's importance signal: Gmail's IMPORTANT label, Graph's `high`. */
  important: boolean;
  /**
   * Derived from the account's sender rules. Blocked mail is hidden from every
   * other view and listed under Blocked; it normally sits in Spam at the
   * provider.
   */
  blocked: boolean;
  attachment: boolean;
  /** Metadata for incoming files; the bytes are only fetched on download. */
  attachments?: AttachmentMeta[];
  label?: string;
  /** Provider label ids; lets the list filter by a user label with no request. */
  labelIds: string[];
  folder: string;
  /** Plain-text body, present for messages fetched from a provider. */
  body?: string;
  /**
   * Sanitized HTML for the reading pane. Rust removes scripts, event handlers,
   * forms, frames, and remote CSS before this reaches React.
   */
  bodyHtml?: string;
  /** Buttons and action links found in the message's HTML. */
  links?: MailLink[];
  /** How this message asks to be unsubscribed from, when it does. */
  unsubscribe?: Unsubscribe;
};

/** What a backup job is doing, so Settings can label its progress panel. */
export type ArchiveJobKind = "messages" | "folder" | "rule" | "export" | "verify";

/** How a backup job ended, or that it is still running. */
export type ArchiveJobStatus = "running" | "done" | "cancelled" | "failed";

/** One running or finished backup job. */
export type ArchiveJob = {
  id: string;
  kind: ArchiveJobKind;
  status: ArchiveJobStatus;
  accountId: string;
  /** The folder, rule, or file the job targets. */
  target: string;
  processed: number;
  archived: number;
  skipped: number;
  /** The subject currently being written, so progress reads like mail. */
  current: string;
  startedAt: string;
};

/**
 * The local backup as Settings describes it.
 *
 * `available` is false when the folder is missing, read-only, or on a drive
 * that was removed; the app keeps running and disables the backup actions.
 */
export type ArchiveStatus = {
  /** Absolute path of the archive root: database plus attachments. */
  path: string;
  available: boolean;
  schemaVersion: number;
  messages: number;
  /** Attachments whose bytes are actually on disk. */
  attachments: number;
  storedBytes: number;
  /** Largest attachment saved to disk, in megabytes. */
  maxAttachmentMb: number;
  lastRun: string | null;
  lastError: string | null;
  job: ArchiveJob | null;
};

/** The options the backup section can change without moving the archive. */
export type ArchiveOptions = {
  /** 1–500 MB per file. */
  maxAttachmentMb: number;
};

/** Which action `archiveMove` takes on the chosen folder. */
export type ArchiveMoveMode = "open" | "create" | "move";

/** The result of an integrity check. */
export type ArchiveVerify = {
  database: "ok" | "damaged";
  /** Stored rows whose file is absent or the wrong size. */
  missingFiles: number;
  /** Files in `attachments/` that no row points at. */
  orphanFiles: number;
  checkedAt: string;
};

/** The id a started backup returns, so the interface can follow its progress. */
export type ArchiveJobStarted = {
  jobId: string;
};

/** One archived message, as the inbox row badge reads it. */
export type ArchiveMark = {
  /** `"<account_id>:<provider_message_id>"`, matching `Mail.id`. */
  messageId: string;
  archivedAt: string;
};

/** One sender rule, scoped to the account whose provider search it uses. */
export type ArchiveRule = {
  id: string;
  accountId: string;
  pattern: string;
  lastRunAt: string | null;
  archived: number;
  lastError: string | null;
};

/** What one `.mbox` export wrote. */
export type ArchiveExport = {
  path: string;
  messages: number;
  attachments: number;
  /** Attachments whose bytes were gone when the export ran. */
  missing: number;
  bytes: number;
};

/** The progress a running backup pushes to the interface. */
export type ArchiveProgress = {
  jobId: string;
  kind: ArchiveJobKind;
  target: string;
  processed: number;
  archived: number;
  skipped: number;
  current: string;
  /** A non-fatal message for the page in flight, when one page failed. */
  error: string | null;
};

/** One saved message as the local archive browser lists it. */
export type ArchivedMessage = {
  /** `"<account_id>:<provider_message_id>"`, the same shape as `Mail.id`. */
  id: string;
  accountId: string;
  folder: string;
  sender: string;
  address: string;
  recipients: string;
  subject: string;
  preview: string;
  receivedAt: string;
  unread: boolean;
  starred: boolean;
  important: boolean;
  attachment: boolean;
  labelIds: string[];
  /** How the message entered the archive: selected, folder crawl, or rule. */
  source: "messages" | "folder" | "rule";
  archivedAt: string;
};

/** One attachment of a saved message, including whether its bytes survived. */
export type ArchivedAttachment = {
  id: string;
  name: string;
  mimeType: string;
  size: number;
  state: "stored" | "metadata" | "too_large" | "failed";
};

/** Everything the archive reading pane needs for one saved copy. */
export type ArchivedMessageDetail = {
  message: ArchivedMessage;
  cc: string;
  rfcMessageId: string;
  body: string;
  bodyHtml?: string;
  links: MailLink[];
  unsubscribe?: Unsubscribe;
  attachments: ArchivedAttachment[];
};

/** What emptying one account's saved copies removed. */
export type ArchiveDeleteResult = {
  messages: number;
  attachments: number;
};

/** Which folders may raise a desktop notification. */
export type NotificationScope = "inbox_spam" | "inbox" | "spam";

/** The saved native-notification choices, mirrored from `NotificationSettings` in Rust. */
export type NotificationSettings = {
  desktop: boolean;
  preview: boolean;
  scope: NotificationScope;
  /** Whether MailFlow checks Inbox and Spam for mail while idle. */
  background: boolean;
};

/** Sentinel used by the UI when the unified inbox is selected. */
export const UNIFIED_INBOX = "all" as const;

export type AccountSelection = string | typeof UNIFIED_INBOX;

export function accountTypeLabel(type: AccountType): string {
  return type === "work" ? "Work account" : "Personal account";
}

/**
 * Derives the visual brand from the API kind and the email domain.
 * Never stored: it can always be recomputed, so it cannot drift from the data.
 */
export function providerBrand(account: Pick<Account, "kind" | "email">): ProviderBrand {
  if (account.kind === "google") return "gmail";

  const domain = account.email.split("@")[1]?.toLowerCase() ?? "";
  if (domain === "hotmail.com" || domain.startsWith("hotmail.")) return "hotmail";
  if (domain === "outlook.com" || domain.startsWith("outlook.")) return "outlook";
  return "microsoft";
}
