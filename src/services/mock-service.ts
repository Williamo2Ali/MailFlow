import { accounts, messages } from "@/components/mail/mail-data";
import {
  domainOf,
  isValidAddress,
  isPublicMailDomain,
  normalizeAddress,
  senderMatches,
  type BlockRule,
} from "@/components/mail/block-pattern";
import type {
  AccountSelection,
  ArchiveDeleteResult,
  ArchiveExport,
  ArchiveJobKind,
  ArchiveJobStarted,
  ArchiveMark,
  ArchiveMoveMode,
  ArchiveOptions,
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
 * In-memory implementation used in the browser and in tests.
 * It must stay free of network access and side effects, so the sample messages
 * are copied and every change lives only for the current page session.
 */
let store: Mail[] = messages.map((message) => ({
  ...message,
  labelIds: [...message.labelIds],
  blocked: false,
}));

/** Sender rules, per account, for the browser preview only. */
let blockedRules: BlockedSender[] = [];

function blockedPatterns(): BlockRule[] {
  return blockedRules.map(({ kind, pattern }) => ({ kind, pattern }));
}

/** Recomputes the derived flag the same way the Rust writer does. */
function withBlocked(message: Mail): Mail {
  // Sent and drafts are never hidden, whatever their sender says.
  if (message.folder === "sent" || message.folder === "drafts") {
    return { ...message, blocked: false };
  }

  return { ...message, blocked: senderMatches(message.address, blockedPatterns()) };
}

function deriveLabels(): Label[] {
  const labels = new Map<string, Label>();

  for (const message of store) {
    for (const providerId of message.labelIds) {
      const id = `${message.accountId}:${providerId}`;
      if (labels.has(id)) continue;
      labels.set(id, {
        id,
        accountId: message.accountId,
        providerId,
        name: providerId.replace(/^label_/, ""),
        count: 0,
      });
    }
  }

  return [...labels.values()];
}

let labels = deriveLabels();
let reports: SendReport[] = [];

/**
 * The browser has no native preview, so it returns one fixed, safe document.
 * This keeps the button and dialog usable in `npm run dev` without pretending
 * that the file was parsed.
 */
function samplePreview(): AttachmentPreview {
  return {
    kind: "text",
    html: `<!doctype html><html dir="auto"><head><meta charset="utf-8"><style>body{font-family:"Segoe UI",Tahoma,sans-serif;margin:16px;line-height:1.6;color:#1f2937}</style></head><body><p><b>Preview sample</b></p><p>Attachments are rendered in the desktop app. This placeholder keeps the browser preview usable.</p></body></html>`,
    note: "The browser preview shows a sample. Open the desktop app for the real file.",
  };
}

/**
 * A preview archive.
 *
 * The browser has no file system, so this object is the whole backup: it shows
 * the section's shape without pretending that bytes were written anywhere.
 */
let archive: ArchiveStatus = {
  path: "%APPDATA%\\app.mailflow.desktop\\archive",
  available: true,
  schemaVersion: 1,
  messages: 0,
  attachments: 0,
  storedBytes: 0,
  maxAttachmentMb: 50,
  lastRun: null,
  lastError: null,
  job: null,
};

/** The preview's rules and row badges, so the section has something to show. */
let archiveRules: ArchiveRule[] = [];
let archiveMarks: ArchiveMark[] = [];
let archiveJobCount = 0;

/** The browser preview keeps the notification choices for the session only. */
let notificationSettings: NotificationSettings = {
  desktop: true,
  preview: true,
  scope: "inbox_spam",
  background: true,
};

function startPreviewJob(kind: ArchiveJobKind): ArchiveJobStarted {
  archiveJobCount += 1;
  const jobId = `preview-job-${archiveJobCount}`;
  archive = {
    ...archive,
    job: {
      id: jobId,
      kind,
      status: "running",
      accountId: "",
      target: "",
      processed: 0,
      archived: 0,
      skipped: 0,
      current: "",
      startedAt: new Date().toISOString(),
    },
  };
  return { jobId };
}

/** The archived rows the preview browser can draw from its marked messages. */
function archivedPreviewRows(
  accountId: string,
  folder?: string,
  search?: string,
): Array<{ message: Mail; archivedAt: string }> {
  const needle = search?.trim().toLowerCase() ?? "";
  const marks = new Map(
    archiveMarks
      .filter((mark) => mark.messageId.startsWith(`${accountId}:`))
      .map((mark) => [mark.messageId, mark.archivedAt]),
  );

  return store
    .filter((message) => message.accountId === accountId && marks.has(message.id))
    .filter((message) => !folder || message.folder === folder)
    .filter((message) => {
      if (!needle) return true;
      return [message.sender, message.address, message.subject, message.preview, message.body ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(needle);
    })
    .map((message) => ({ message, archivedAt: marks.get(message.id) ?? "" }))
    .sort((left, right) => right.archivedAt.localeCompare(left.archivedAt));
}

function previewArchived(message: Mail, archivedAt: string): ArchivedMessage {
  return {
    id: message.id,
    accountId: message.accountId,
    folder: message.folder,
    sender: message.sender,
    address: message.address,
    recipients: message.recipients ?? "",
    subject: message.subject,
    preview: message.preview,
    receivedAt: message.time,
    unread: message.unread,
    starred: message.starred,
    important: message.important,
    attachment: message.attachment,
    labelIds: message.labelIds,
    source: "messages",
    archivedAt,
  };
}

/** The provider part of an `account:provider` label id. */
function providerOf(labelId: string): string {
  return labelId.slice(labelId.indexOf(":") + 1);
}

function recountLabels() {
  for (const label of labels) {
    // Trash is a place, not a label: a deleted message no longer counts here.
    label.count = store.filter(
      (message) => message.folder !== "trash" && message.labelIds.includes(label.providerId),
    ).length;
  }
}

function applyAction(message: Mail, action: MessageAction): Mail {
  switch (action) {
    case "star":
      return { ...message, starred: true };
    case "unstar":
      return { ...message, starred: false };
    case "important":
      return { ...message, important: true };
    case "unimportant":
      return { ...message, important: false };
    case "read":
      return { ...message, unread: false };
    case "unread":
      return { ...message, unread: true };
    case "archive":
      return { ...message, folder: "archive" };
    case "trash":
      return { ...message, folder: "trash" };
    case "spam":
      return { ...message, folder: "spam" };
  }
}

function selected(accountId: AccountSelection): Mail[] {
  return accountId === "all" ? store : store.filter((m) => m.accountId === accountId);
}

/**
 * The recipients of a draft, which the sample message itself cannot carry:
 * a cached message stores the sender, not the people a draft is addressed to.
 */
const draftRecipients = new Map<string, DraftDetails>();

/** A plain-text body becomes one paragraph per line for the sample preview. */
function draftPreview(body: string): string {
  return body.replace(/\s+/g, " ").trim().slice(0, 120);
}

/** How long the browser preview pretends the network takes, in milliseconds. */
const MOCK_LATENCY_MS = import.meta.env.MODE === "test" ? 0 : 700;

export const mockMailService: MailService = {
  async listAccounts() {
    return accounts;
  },

  async listMessages({ accountId }) {
    // A little latency keeps the skeleton visible in the browser preview; the
    // test runner skips it so the suite stays fast.
    await new Promise((resolve) => setTimeout(resolve, MOCK_LATENCY_MS));
    return selected(accountId).map(withBlocked);
  },

  async listCachedMessages(accountId) {
    return selected(accountId).map(withBlocked);
  },

  async setActiveAccount() {
    // The browser preview has no background loop to follow the account.
  },

  async loadMoreMessages(accountId) {
    return selected(accountId).map(withBlocked);
  },

  async hasMoreMessages() {
    return false;
  },

  async saveMessageText(_accountId, messageId) {
    const message = messages.find((m) => m.id === messageId);
    const text = message
      ? `Subject: ${message.subject}\nFrom: ${message.sender} <${message.address}>\nDate: ${message.time}\n\n${message.preview}\n`
      : "";
    const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = `${message?.subject ?? "message"}.txt`;
    link.click();
    URL.revokeObjectURL(url);

    return "Downloads";
  },

  async downloadAttachment() {
    throw new Error("Downloading attachments works in the desktop app.");
  },

  async previewAttachment(): Promise<AttachmentPreview> {
    return samplePreview();
  },

  async openMessageLink(url: string) {
    // The browser preview has no native browser picker; a new tab is enough.
    window.open(url, "_blank", "noopener,noreferrer");
  },

  async unsubscribeMessage(): Promise<UnsubscribeResult> {
    throw new Error("Unsubscribing works in the desktop app.");
  },

  async messageAction(messageIds, action) {
    const ids = new Set(messageIds);
    store = store.map((message) => (ids.has(message.id) ? applyAction(message, action) : message));
    recountLabels();
  },

  async blockSender({ accountId, address, blockAddress, blockDomain }) {
    if (!blockAddress && !blockDomain) {
      throw new Error("Choose the address, the domain, or both.");
    }

    const parsed = normalizeAddress(address);
    if (!parsed || !isValidAddress(parsed)) {
      throw new Error("Enter an address like name@example.com.");
    }
    const account = accounts.find((candidate) => candidate.id === accountId);
    if (account && account.email.toLowerCase() === parsed) {
      throw new Error("You cannot block your own address.");
    }

    const domain = domainOf(parsed);
    if (blockDomain && isPublicMailDomain(domain)) {
      throw new Error(
        `${domain} is a public mailbox provider. Block the sender's address instead.`,
      );
    }

    const visible = (message: Mail) =>
      message.accountId === accountId && message.folder !== "sent" && message.folder !== "drafts";
    const before = store.filter(
      (message) => visible(message) && senderMatches(message.address, blockedPatterns()),
    ).length;

    const rules: BlockRule[] = [];
    if (blockAddress) rules.push({ kind: "address", pattern: parsed });
    if (blockDomain) rules.push({ kind: "domain", pattern: domain });
    const now = new Date().toISOString();
    for (const rule of rules) {
      const exists = blockedRules.some(
        (candidate) =>
          candidate.accountId === accountId &&
          candidate.kind === rule.kind &&
          candidate.pattern === rule.pattern,
      );
      if (exists) continue;
      blockedRules = [
        ...blockedRules,
        {
          id: `${accountId}:${rule.kind}:${rule.pattern}`,
          accountId,
          kind: rule.kind,
          pattern: rule.pattern,
          createdAt: now,
        },
      ];
    }

    const after = store.filter(
      (message) => visible(message) && senderMatches(message.address, blockedPatterns()),
    ).length;

    // Mail already in Inbox follows the rule to Spam, as the provider would.
    const moved = store.filter(
      (message) =>
        visible(message) &&
        message.folder === "inbox" &&
        senderMatches(message.address, blockedPatterns()),
    );
    const movedIds = new Set(moved.map((message) => message.id));
    store = store.map((message) =>
      movedIds.has(message.id) ? { ...message, folder: "spam" } : message,
    );
    recountLabels();

    const result: BlockResult = {
      blocked: Math.max(0, after - before),
      moved: movedIds.size,
      failed: 0,
      pending: 0,
    };
    return result;
  },

  async unblockSender(id) {
    blockedRules = blockedRules.filter((rule) => rule.id !== id);
  },

  async listBlockedSenders(accountId) {
    return accountId ? blockedRules.filter((rule) => rule.accountId === accountId) : blockedRules;
  },

  async deleteMessagesForever(messageIds) {
    const ids = new Set(messageIds);
    let deleted = 0;
    let failed = 0;
    for (const id of ids) {
      const message = store.find((item) => item.id === id);
      if (!message || message.folder !== "trash") {
        failed += 1;
        continue;
      }
      deleted += 1;
    }
    store = store.filter((message) => !(ids.has(message.id) && message.folder === "trash"));
    recountLabels();
    return { deleted, failed };
  },

  async emptyTrash(accountId) {
    const before = store.length;
    store = store.filter(
      (message) => !(message.accountId === accountId && message.folder === "trash"),
    );
    recountLabels();
    return { deleted: before - store.length, failed: 0 };
  },

  async listLabels(accountId) {
    recountLabels();
    return accountId === "all" ? labels : labels.filter((label) => label.accountId === accountId);
  },

  async createLabel(accountId, name) {
    const id = `${accountId}:label_${name.trim()}`;
    const existing = labels.find((label) => label.id === id);
    if (existing) return existing;

    const label: Label = {
      id,
      accountId,
      providerId: `label_${name.trim()}`,
      name: name.trim(),
      count: 0,
    };
    labels = [...labels, label];
    return label;
  },

  async renameLabel(labelId, name) {
    labels = labels.map((label) => (label.id === labelId ? { ...label, name } : label));
  },

  async setMessageLabel(labelId, messageIds, add) {
    const ids = new Set(messageIds);
    const providerId = providerOf(labelId);

    store = store.map((message) => {
      if (!ids.has(message.id)) return message;
      const has = message.labelIds.includes(providerId);
      if (add === has) return message;
      return {
        ...message,
        labelIds: add
          ? [...message.labelIds, providerId]
          : message.labelIds.filter((id) => id !== providerId),
      };
    });
    recountLabels();
  },

  async sendMessage(message: OutgoingMail) {
    const from = accounts.find((account) => account.id === message.accountId);
    const name = from?.name ?? "You";
    const sent: Mail = {
      id: `${message.accountId}:sent_${Date.now()}`,
      accountId: message.accountId,
      sender: name,
      address: from?.email ?? "",
      recipients: message.to,
      initials: name.slice(0, 1).toUpperCase(),
      subject: message.subject.trim() || "(no subject)",
      preview: draftPreview(message.body),
      time: "Just now",
      unread: false,
      starred: false,
      important: false,
      blocked: false,
      attachment: (message.attachments?.length ?? 0) > 0,
      labelIds: [],
      folder: "sent",
      body: message.body,
    };

    // Sending a draft replaces it, exactly as Gmail does.
    if (message.draftMessageId) {
      store = store.filter((item) => item.id !== message.draftMessageId);
      draftRecipients.delete(message.draftMessageId);
    }

    store = [sent, ...store];

    const now = new Date().toISOString();
    const report: SendReport = {
      id: `send_${Date.now()}`,
      accountId: message.accountId,
      messageId: sent.id,
      providerId: sent.id.slice(sent.id.indexOf(":") + 1),
      threadId: "",
      recipients: message.to,
      cc: message.cc,
      bcc: message.bcc,
      subject: sent.subject,
      status: "accepted",
      error: "",
      bounceStatus: "",
      bounceDetail: "",
      bounceRecipients: "",
      bounceMessageId: "",
      createdAt: now,
      updatedAt: now,
    };
    reports = [report, ...reports];

    return report;
  },

  async listSendReports(accountId) {
    return accountId === "all" ? reports : reports.filter((item) => item.accountId === accountId);
  },

  async saveDraft(message: OutgoingMail): Promise<DraftSaved> {
    const from = accounts.find((account) => account.id === message.accountId);
    const name = from?.name ?? "You";
    const messageId = message.draftMessageId ?? `${message.accountId}:draft_${Date.now()}`;
    const draftId = draftRecipients.get(messageId)?.draftId ?? `draft_${Date.now()}`;

    draftRecipients.set(messageId, {
      draftId,
      to: message.to,
      cc: message.cc,
      bcc: message.bcc,
      body: message.body,
      ...(message.html ? { bodyHtml: message.html } : {}),
    });

    const existing = store.find((item) => item.id === messageId);
    if (existing) {
      store = store.map((item) =>
        item.id === messageId
          ? {
              ...item,
              subject: message.subject.trim() || "(no subject)",
              preview: draftPreview(message.body),
              body: message.body,
              ...(message.html ? { bodyHtml: message.html } : {}),
              attachment: (message.attachments?.length ?? 0) > 0,
            }
          : item,
      );
    } else {
      store = [
        {
          id: messageId,
          accountId: message.accountId,
          sender: name,
          address: from?.email ?? "",
          initials: name.slice(0, 1).toUpperCase(),
          subject: message.subject.trim() || "(no subject)",
          preview: draftPreview(message.body),
          time: "Draft",
          unread: false,
          starred: false,
          important: false,
          blocked: false,
          attachment: (message.attachments?.length ?? 0) > 0,
          labelIds: [],
          folder: "drafts",
          body: message.body,
          ...(message.html ? { bodyHtml: message.html } : {}),
        },
        ...store,
      ];
    }

    return { messageId, draftId };
  },

  async draftDetails(messageId: string): Promise<DraftDetails> {
    return (
      draftRecipients.get(messageId) ?? {
        draftId: "",
        to: "",
        cc: "",
        bcc: "",
      }
    );
  },

  async pickAttachments(): Promise<AttachmentInfo[]> {
    throw new Error("Attaching files works in the desktop app.");
  },

  async listBrowsers(): Promise<BrowserInfo[]> {
    return [];
  },

  async pickBrowser(): Promise<string | null> {
    throw new Error("Choosing a browser works in the desktop app.");
  },

  async addAccount() {
    throw new Error("Connecting a real account is available in the desktop app.");
  },

  async cancelAddAccount() {
    // Nothing is waiting in the browser preview.
  },

  async removeAccount() {
    // Sample accounts are bundled, so there is nothing to remove.
  },

  async archiveStatus(): Promise<ArchiveStatus> {
    return archive;
  },

  async archiveSetOptions(options: ArchiveOptions): Promise<ArchiveStatus> {
    archive = {
      ...archive,
      maxAttachmentMb: Math.min(500, Math.max(1, Math.round(options.maxAttachmentMb))),
    };
    return archive;
  },

  async archivePickFolder(): Promise<string | null> {
    throw new Error("Choosing a backup folder works in the desktop app.");
  },

  async archiveMove(path: string, mode: ArchiveMoveMode): Promise<ArchiveStatus> {
    // The preview keeps one in-memory archive; it never touches a disk.
    archive = {
      ...archive,
      path,
      available: mode !== "open",
      lastError: mode === "open" ? "That folder does not contain a MailFlow archive." : null,
    };
    return archive;
  },

  async archiveOpenFolder(): Promise<void> {
    throw new Error("Opening the backup folder works in the desktop app.");
  },

  async archiveVerify(): Promise<ArchiveVerify> {
    return {
      database: "ok",
      missingFiles: 0,
      orphanFiles: 0,
      checkedAt: new Date().toISOString(),
    };
  },

  async archiveBackupMessages(messageIds: string[]): Promise<ArchiveJobStarted> {
    // The preview marks rows and counts them; nothing is written to a disk.
    const started = startPreviewJob("messages");
    const known = new Set(archiveMarks.map((mark) => mark.messageId));
    const added = messageIds.filter((id) => !known.has(id));

    archiveMarks = [
      ...archiveMarks,
      ...added.map((messageId) => ({ messageId, archivedAt: new Date().toISOString() })),
    ];
    archive = {
      ...archive,
      messages: archive.messages + added.length,
      lastRun: new Date().toISOString(),
      job: archive.job
        ? {
            ...archive.job,
            target: `${added.length} selected message(s)`,
            processed: added.length,
            archived: added.length,
            status: "done",
          }
        : null,
    };

    return started;
  },

  async archiveBackupFolder(
    accountId: string,
    folder: string,
    full?: boolean,
  ): Promise<ArchiveJobStarted> {
    const started = startPreviewJob("folder");
    if (archive.job) {
      archive = {
        ...archive,
        job: {
          ...archive.job,
          accountId,
          target: `${accountId} · ${folder}`,
          processed: full ? 25 : 0,
          status: "done",
        },
      };
    }
    return started;
  },

  async archiveListRules(): Promise<ArchiveRule[]> {
    return archiveRules;
  },

  async archiveAddRule(accountId: string, pattern: string): Promise<ArchiveRule> {
    const rule: ArchiveRule = {
      id: `preview-rule-${archiveRules.length + 1}`,
      accountId,
      pattern: pattern.trim(),
      lastRunAt: null,
      archived: 0,
      lastError: null,
    };
    archiveRules = [...archiveRules, rule];
    return rule;
  },

  async archiveDeleteRule(ruleId: string): Promise<void> {
    archiveRules = archiveRules.filter((rule) => rule.id !== ruleId);
  },

  async archiveRunRule(ruleId: string, full?: boolean): Promise<ArchiveJobStarted> {
    const rule = archiveRules.find((candidate) => candidate.id === ruleId);
    if (!rule) throw new Error("That rule no longer exists.");

    const started = startPreviewJob("rule");
    archiveRules = archiveRules.map((candidate) =>
      candidate.id === ruleId
        ? { ...candidate, lastRunAt: new Date().toISOString(), lastError: null }
        : candidate,
    );
    if (archive.job) {
      archive = {
        ...archive,
        job: {
          ...archive.job,
          accountId: rule.accountId,
          target: `${rule.accountId} · from ${rule.pattern}`,
          processed: full ? 25 : 0,
          status: "done",
        },
      };
    }
    return started;
  },

  async archiveCancel(): Promise<boolean> {
    if (!archive.job || archive.job.status !== "running") return false;
    archive = { ...archive, job: { ...archive.job, status: "cancelled" } };
    return true;
  },

  async archiveMarks(accountId: string): Promise<ArchiveMark[]> {
    return archiveMarks.filter((mark) => mark.messageId.startsWith(`${accountId}:`));
  },

  async archiveListMessages({
    accountId,
    folder,
    search,
    limit = 100,
    offset = 0,
  }: {
    accountId: string;
    folder?: string;
    search?: string;
    limit?: number;
    offset?: number;
  }): Promise<ArchivedMessage[]> {
    const rows = archivedPreviewRows(accountId, folder, search);
    return rows
      .slice(offset, offset + limit)
      .map(({ message, archivedAt }) => previewArchived(message, archivedAt));
  },

  async archiveCountMessages({
    accountId,
    folder,
    search,
  }: {
    accountId: string;
    folder?: string;
    search?: string;
  }): Promise<number> {
    return archivedPreviewRows(accountId, folder, search).length;
  },

  async archiveGetMessage(messageId: string): Promise<ArchivedMessageDetail | null> {
    const mark = archiveMarks.find((candidate) => candidate.messageId === messageId);
    const message = store.find((candidate) => candidate.id === messageId);
    if (!mark || !message) return null;

    return {
      message: previewArchived(message, mark.archivedAt),
      cc: "",
      rfcMessageId: "",
      body: message.body ?? message.preview,
      ...(message.bodyHtml ? { bodyHtml: message.bodyHtml } : {}),
      links: message.links ?? [],
      ...(message.unsubscribe ? { unsubscribe: message.unsubscribe } : {}),
      attachments: (message.attachments ?? []).map((attachment) => ({
        id: attachment.id,
        name: attachment.name,
        mimeType: attachment.mimeType,
        size: attachment.size,
        state: "stored" as const,
      })),
    };
  },

  async archiveSaveAttachment(): Promise<string | null> {
    throw new Error("Saving an archived attachment works in the desktop app.");
  },

  async archivePreviewAttachment(): Promise<AttachmentPreview> {
    return samplePreview();
  },

  async archiveDeleteMessage(messageId: string): Promise<boolean> {
    const before = archiveMarks.length;
    archiveMarks = archiveMarks.filter((mark) => mark.messageId !== messageId);
    const removed = before - archiveMarks.length;
    archive = {
      ...archive,
      messages: Math.max(0, archive.messages - removed),
      attachments: Math.max(0, archive.attachments - removed),
    };
    return removed > 0;
  },

  async archiveClear(accountId: string): Promise<ArchiveDeleteResult> {
    const kept = archiveMarks.filter((mark) => !mark.messageId.startsWith(`${accountId}:`));
    const messages = archiveMarks.length - kept.length;
    archiveMarks = kept;
    archive = {
      ...archive,
      messages: Math.max(0, archive.messages - messages),
      attachments: Math.max(0, archive.attachments - messages),
    };
    return { messages, attachments: messages };
  },

  async archiveDeleteBackup(): Promise<void> {
    archiveMarks = [];
    archiveRules = [];
    archive = {
      ...archive,
      messages: 0,
      attachments: 0,
      storedBytes: 0,
      lastRun: null,
      lastError: null,
      job: null,
    };
  },

  async archiveExportMbox(): Promise<ArchiveExport | null> {
    throw new Error("Exporting a mailbox works in the desktop app.");
  },

  async getNotificationSettings(): Promise<NotificationSettings> {
    return { ...notificationSettings };
  },

  async setNotificationSettings(settings: NotificationSettings): Promise<void> {
    notificationSettings = { ...settings };
  },

  async testNotification(): Promise<void> {
    // A browser has no Windows toast; the preview simply accepts the request.
  },
};
