import type { Mail } from "@/types/domain";

/**
 * The bell's source: unread mail in Inbox and Spam for the account the
 * workspace is showing. Spam is included because a message that lands there
 * is exactly the kind the person still wants to hear about once.
 */
export function splitAlerts(messages: Mail[]) {
  const inbox = messages.filter((message) => message.unread && message.folder === "inbox");
  const spam = messages.filter((message) => message.unread && message.folder === "spam");
  return { inbox, spam, all: [...inbox, ...spam] };
}

/** The sidebar's own capitalisation, so `selectFolder` receives a real folder. */
const KNOWN: Record<string, string> = {
  inbox: "Inbox",
  spam: "Spam",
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
