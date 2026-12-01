import type {
  Account,
  AccountSelection,
  ArchiveExport,
  ArchiveJobStarted,
  ArchiveMark,
  ArchiveMoveMode,
  ArchiveOptions,
  ArchiveDeleteResult,
  ArchiveRule,
  ArchiveStatus,
  ArchiveVerify,
  ArchivedMessage,
  ArchivedMessageDetail,
  AttachmentInfo,
  AttachmentPreview,
  BlockedSender,
  BlockResult,
  BrowserInfo,
  DeleteResult,
  DraftDetails,
  DraftSaved,
  Label,
  Mail,
  MessageAction,
  NotificationSettings,
  OutgoingMail,
  ProviderKind,
  SendReport,
  UnsubscribeResult,
} from "@/types/domain";

/**
 * The only surface the React layer may use to reach mail data.
 * Implementations: `mock-service.ts` (browser) and `tauri-service.ts` (desktop).
 * Keep this interface small and provider-neutral; extend it per phase.
 */

export type MailQuery = {
  accountId: AccountSelection;
  /** Gmail folder key: inbox, starred, sent, drafts, archive, spam, trash. */
  folder: string;
  /** Ask the native layer to bypass its short sync throttle. */
  refresh?: boolean;
};

export interface MailService {
  listAccounts(): Promise<Account[]>;
  listMessages(query: MailQuery): Promise<Mail[]>;
  /** Cached rows only; never talks to a provider. Lets the list paint at once. */
  listCachedMessages(accountId: AccountSelection): Promise<Mail[]>;
  /** Tells the native layer which account the interface is showing. */
  setActiveAccount(accountId: string | null): Promise<void>;
  /** Fetches the next older page and returns the full cached list. */
  loadMoreMessages(accountId: AccountSelection, folder: string): Promise<Mail[]>;
  /** Whether Gmail still has older messages for this folder. */
  hasMoreMessages(accountId: AccountSelection, folder: string): Promise<boolean>;
  /** Writes one message to a text file and returns its path. */
  saveMessageText(accountId: string, messageId: string): Promise<string>;
  /** Fetches one attachment and saves it where the person chooses. */
  downloadAttachment(messageId: string, attachmentId: string): Promise<string | null>;
  /** Renders one attachment as sanitized HTML in Rust. */
  previewAttachment(messageId: string, attachmentId: string): Promise<AttachmentPreview>;
  /** Opens a link from a message body in the chosen browser, or the system default. */
  openMessageLink(url: string, browserPath?: string): Promise<void>;
  /** Unsubscribes using the method the message advertised. */
  unsubscribeMessage(messageId: string): Promise<UnsubscribeResult>;
  /** Stars, marks important, reads, archives, trashes, or spams a set of messages. */
  messageAction(messageIds: string[], action: MessageAction): Promise<void>;
  /**
   * Hides all mail from one sender and moves what is in Inbox to Spam.
   *
   * `blockAddress` and `blockDomain` may both be on; the domain is derived from
   * the address. A public mailbox domain is refused in Rust.
   */
  blockSender(input: {
    accountId: string;
    address: string;
    blockAddress: boolean;
    blockDomain: boolean;
  }): Promise<BlockResult>;
  /** Removes one local rule; mail already in Spam stays there. */
  unblockSender(id: string): Promise<void>;
  /** Every blocked sender of one account, or of every account. */
  listBlockedSenders(accountId?: string): Promise<BlockedSender[]>;
  /** Deletes messages for good. Only messages already in Trash are accepted. */
  deleteMessagesForever(messageIds: string[]): Promise<DeleteResult>;
  /** Empties the provider's Trash folder for good. */
  emptyTrash(accountId: string): Promise<DeleteResult>;
  /** User labels for the sidebar, refreshed from Gmail when possible. */
  listLabels(accountId: AccountSelection): Promise<Label[]>;
  /** Creates a Gmail label on one account. */
  createLabel(accountId: string, name: string): Promise<Label>;
  /** Renames a label; Gmail never loses it. */
  renameLabel(labelId: string, name: string): Promise<void>;
  /** Adds or removes one label on a set of messages. */
  setMessageLabel(labelId: string, messageIds: string[], add: boolean): Promise<void>;
  /** Sends one message through the account's provider and returns its report. */
  sendMessage(message: OutgoingMail): Promise<SendReport>;
  /** Every send attempt recorded for the selection, newest first. */
  listSendReports(accountId: AccountSelection): Promise<SendReport[]>;
  /** Saves the composer as a Gmail draft and returns its ids. */
  saveDraft(message: OutgoingMail): Promise<DraftSaved>;
  /** The recipients behind a cached draft, so the composer can reopen it. */
  draftDetails(messageId: string): Promise<DraftDetails>;
  /** Opens the native file picker; only paths and sizes cross the boundary. */
  pickAttachments(): Promise<AttachmentInfo[]>;
  /** Browsers installed on this machine, so each account can sign in where it lives. */
  listBrowsers(): Promise<BrowserInfo[]>;
  /** Opens the native picker for a browser installed outside the usual folders. */
  pickBrowser(): Promise<string | null>;
  /**
   * Starts the sign-in flow.
   *
   * `browserPath` picks the browser that opens Google; `emailHint` pre-selects
   * the account in the chooser.
   */
  addAccount(kind: ProviderKind, browserPath?: string, emailHint?: string): Promise<Account>;
  /** Stops a sign-in that is still waiting, so the dialog can close at once. */
  cancelAddAccount(): Promise<void>;
  removeAccount(accountId: string): Promise<void>;
  /** The local backup's path, counts, size, options, and current job. */
  archiveStatus(): Promise<ArchiveStatus>;
  /** Saves the attachment cap; moving the archive goes through `archiveMove`. */
  archiveSetOptions(options: ArchiveOptions): Promise<ArchiveStatus>;
  /** Opens the native folder picker; returns null when it is cancelled. */
  archivePickFolder(): Promise<string | null>;
  /** Opens, creates, or moves the archive in the chosen folder. */
  archiveMove(path: string, mode: ArchiveMoveMode): Promise<ArchiveStatus>;
  /** Shows the archive root in the file manager. */
  archiveOpenFolder(): Promise<void>;
  /** Checks the database and the attachment folder, without changing either. */
  archiveVerify(): Promise<ArchiveVerify>;
  /** Copies the selected cached messages, then downloads their attachments. */
  archiveBackupMessages(messageIds: string[]): Promise<ArchiveJobStarted>;
  /** Crawls one folder with the archive's own cursor. */
  archiveBackupFolder(
    accountId: string,
    folder: string,
    full?: boolean,
  ): Promise<ArchiveJobStarted>;
  /** Every sender rule, for Settings. */
  archiveListRules(): Promise<ArchiveRule[]>;
  /** Stores a sender pattern scoped to one account. */
  archiveAddRule(accountId: string, pattern: string): Promise<ArchiveRule>;
  /** Deletes a rule; archived mail is never touched. */
  archiveDeleteRule(ruleId: string): Promise<void>;
  /** Runs a rule against the provider's own sender search. */
  archiveRunRule(ruleId: string, full?: boolean): Promise<ArchiveJobStarted>;
  /** Raises the running job's cancel flag; the page in flight is committed first. */
  archiveCancel(): Promise<boolean>;
  /** Archived message ids for one account, so the inbox can draw its badge. */
  archiveMarks(accountId: string): Promise<ArchiveMark[]>;
  /** One page of saved messages for the local archive browser. */
  archiveListMessages(options: {
    accountId: string;
    folder?: string;
    search?: string;
    limit?: number;
    offset?: number;
  }): Promise<ArchivedMessage[]>;
  /** How many saved messages the same filter matches. */
  archiveCountMessages(options: {
    accountId: string;
    folder?: string;
    search?: string;
  }): Promise<number>;
  /** One saved message with its body and attachment metadata. */
  archiveGetMessage(messageId: string): Promise<ArchivedMessageDetail | null>;
  /** Saves one archived attachment with the native dialog. */
  archiveSaveAttachment(messageId: string, attachmentId: string): Promise<string | null>;
  /** Same preview, from the local archive (works offline). */
  archivePreviewAttachment(messageId: string, attachmentId: string): Promise<AttachmentPreview>;
  /** Deletes one saved copy; the provider mailbox is untouched. */
  archiveDeleteMessage(messageId: string): Promise<boolean>;
  /** Empties one account's saved copies, keeping its sender rules. */
  archiveClear(accountId: string): Promise<ArchiveDeleteResult>;
  /** Deletes the archive database and attachment folder. */
  archiveDeleteBackup(): Promise<void>;
  /** Streams every archived message into one `.mbox`, or `null` when cancelled. */
  archiveExportMbox(path?: string): Promise<ArchiveExport | null>;
  /** The saved Windows-notification choices. */
  getNotificationSettings(): Promise<NotificationSettings>;
  /** Saves the choices; Rust refuses an unknown scope. */
  setNotificationSettings(settings: NotificationSettings): Promise<void>;
  /** Shows one toast even when notifications are switched off. */
  testNotification(): Promise<void>;
}
