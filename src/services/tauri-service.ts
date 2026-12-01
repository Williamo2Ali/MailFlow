import { invoke } from "@tauri-apps/api/core";

import type {
  Account,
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
  SendReport,
  UnsubscribeResult,
} from "@/types/domain";
import type { MailService } from "./contracts";

/**
 * Desktop implementation. Every call maps to one narrow Rust command; no SQL,
 * filesystem, or credential access is exposed to the frontend.
 */
export const tauriMailService: MailService = {
  listAccounts: () => invoke<Account[]>("list_accounts"),

  listMessages: ({ accountId, folder, refresh }) =>
    invoke<Mail[]>("list_messages", { accountId, folder, refresh: refresh ?? false }),

  listCachedMessages: (accountId) => invoke<Mail[]>("cached_messages", { accountId }),

  setActiveAccount: (accountId) => invoke<void>("set_active_account", { accountId }),

  loadMoreMessages: (accountId, folder) =>
    invoke<Mail[]>("load_more_messages", { accountId, folder }),

  hasMoreMessages: (accountId, folder) =>
    invoke<boolean>("has_more_messages", { accountId, folder }),

  saveMessageText: (accountId, messageId) =>
    invoke<string>("save_message_text", { accountId, messageId }),

  downloadAttachment: (messageId, attachmentId) =>
    invoke<string | null>("download_attachment", { messageId, attachmentId }),

  previewAttachment: (messageId, attachmentId) =>
    invoke<AttachmentPreview>("preview_attachment", { messageId, attachmentId }),

  openMessageLink: (url: string, browserPath?: string) =>
    invoke<void>("open_message_link", { url, browserPath: browserPath ?? null }),

  unsubscribeMessage: (messageId: string) =>
    invoke<UnsubscribeResult>("unsubscribe_message", { messageId }),

  messageAction: (messageIds: string[], action: MessageAction) =>
    invoke<void>("message_action", { messageIds, action }),

  blockSender: ({ accountId, address, blockAddress, blockDomain }) =>
    invoke<BlockResult>("block_sender", {
      accountId,
      address,
      blockAddress,
      blockDomain,
    }),

  unblockSender: (id) => invoke<void>("unblock_sender", { id }),

  listBlockedSenders: (accountId) =>
    invoke<BlockedSender[]>("list_blocked_senders", { accountId: accountId ?? null }),

  deleteMessagesForever: (messageIds) =>
    invoke<DeleteResult>("delete_messages_forever", { messageIds }),

  emptyTrash: (accountId) => invoke<DeleteResult>("empty_trash", { accountId }),

  listLabels: (accountId) => invoke<Label[]>("list_labels", { accountId }),

  createLabel: (accountId, name) => invoke<Label>("create_label", { accountId, name }),

  renameLabel: (labelId, name) => invoke<void>("rename_label", { labelId, name }),

  setMessageLabel: (labelId, messageIds, add) =>
    invoke<void>("set_message_label", { labelId, messageIds, add }),

  sendMessage: (message: OutgoingMail) => invoke<SendReport>("send_message", { message }),

  listSendReports: (accountId) => invoke<SendReport[]>("list_send_reports", { accountId }),

  saveDraft: (message: OutgoingMail) => invoke<DraftSaved>("save_draft", { message }),

  draftDetails: (messageId: string) => invoke<DraftDetails>("draft_details", { messageId }),

  pickAttachments: () => invoke<AttachmentInfo[]>("pick_attachments"),

  listBrowsers: () => invoke<BrowserInfo[]>("list_browsers"),

  pickBrowser: () => invoke<string | null>("pick_browser"),

  addAccount: (kind, browserPath, emailHint) =>
    invoke<Account>("add_account", {
      kind,
      browserPath: browserPath ?? null,
      emailHint: emailHint ?? null,
    }),

  cancelAddAccount: () => invoke<void>("cancel_add_account"),

  removeAccount: (accountId) => invoke<void>("remove_account", { accountId }),

  archiveStatus: () => invoke<ArchiveStatus>("archive_status"),

  archiveSetOptions: (options: ArchiveOptions) =>
    invoke<ArchiveStatus>("archive_set_options", { options }),

  archivePickFolder: () => invoke<string | null>("archive_pick_folder"),

  archiveMove: (path: string, mode: ArchiveMoveMode) =>
    invoke<ArchiveStatus>("archive_move", { path, mode }),

  archiveOpenFolder: () => invoke<void>("archive_open_folder"),

  archiveVerify: () => invoke<ArchiveVerify>("archive_verify"),

  archiveBackupMessages: (messageIds) =>
    invoke<ArchiveJobStarted>("archive_backup_messages", { messageIds }),

  archiveBackupFolder: (accountId, folder, full) =>
    invoke<ArchiveJobStarted>("archive_backup_folder", {
      accountId,
      folder,
      full: full ?? false,
    }),

  archiveListRules: () => invoke<ArchiveRule[]>("archive_list_rules"),

  archiveAddRule: (accountId, pattern) =>
    invoke<ArchiveRule>("archive_add_rule", { accountId, pattern }),

  archiveDeleteRule: (ruleId) => invoke<void>("archive_delete_rule", { ruleId }),

  archiveRunRule: (ruleId, full) =>
    invoke<ArchiveJobStarted>("archive_run_rule", { ruleId, full: full ?? false }),

  archiveCancel: () => invoke<boolean>("archive_cancel"),

  archiveMarks: (accountId) => invoke<ArchiveMark[]>("archive_marks", { accountId }),

  archiveListMessages: ({ accountId, folder, search, limit, offset }) =>
    invoke<ArchivedMessage[]>("archive_list_messages", {
      accountId,
      folder: folder ?? null,
      search: search ?? "",
      limit: limit ?? 100,
      offset: offset ?? 0,
    }),

  archiveCountMessages: ({ accountId, folder, search }) =>
    invoke<number>("archive_count_messages", {
      accountId,
      folder: folder ?? null,
      search: search ?? "",
    }),

  archiveGetMessage: (messageId) =>
    invoke<ArchivedMessageDetail | null>("archive_get_message", { messageId }),

  archiveSaveAttachment: (messageId, attachmentId) =>
    invoke<string | null>("archive_save_attachment", { messageId, attachmentId }),

  archivePreviewAttachment: (messageId, attachmentId) =>
    invoke<AttachmentPreview>("archive_preview_attachment", { messageId, attachmentId }),

  archiveDeleteMessage: (messageId) => invoke<boolean>("archive_delete_message", { messageId }),

  archiveClear: (accountId) => invoke<ArchiveDeleteResult>("archive_clear", { accountId }),

  archiveDeleteBackup: () => invoke<void>("archive_delete_backup"),

  archiveExportMbox: (path) =>
    invoke<ArchiveExport | null>("archive_export_mbox", { path: path ?? null }),

  getNotificationSettings: () => invoke<NotificationSettings>("notification_settings"),

  setNotificationSettings: (settings) => invoke<void>("set_notification_settings", { settings }),

  testNotification: () => invoke<void>("test_notification"),
};
