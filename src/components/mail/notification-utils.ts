import type { Mail } from "@/types/domain";

/**
 * The bell's source: unread mail in Inbox and Spam for the account the
 * workspace is showing. Spam is included because a message that lands there
 * is exactly the kind the person still wants to hear about once. Blocked mail
 * is left out: the person already said they never want to hear from it.
 */
export function splitAlerts(messages: Mail[]) {
  const inbox = messages.filter(
    (message) => message.unread && message.folder === "inbox" && !message.blocked,
  );
  const spam = messages.filter(
    (message) => message.unread && message.folder === "spam" && !message.blocked,
  );
  return { inbox, spam, all: [...inbox, ...spam] };
}

/** The sidebar's own capitalisation, so `selectFolder` receives a real folder. */
const KNOWN: Record<string, string> = {
  inbox: "Inbox",
  spam: "Spam",
  blocked: "Blocked",
  sent: "Sent",
  drafts: "Drafts",
  archive: "Archive",
  trash: "Trash",
  starred: "Starred",
  important: "Important",
};

/** An unknown folder still has a destination: Inbox is the safe default. */
export function sidebarFolderName(folder: string): string {
  return KNOWN[folder] ?? "Inbox";
}
