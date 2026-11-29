/**
 * Gmail's "Inbox type": how the Inbox folder groups its rows.
 *
 * `priority` renders sections; the other five only change the order. The
 * preference applies to Inbox alone, so every other folder keeps the plain
 * newest-first list.
 *
 * The list lives outside `preferences.tsx` because that file may only export
 * components for fast refresh; a plain data module keeps it warning-free.
 */
export type InboxType = "default" | "important" | "unread" | "starred" | "priority" | "attachments";

export const INBOX_TYPES: { value: InboxType; label: string; description: string }[] = [
  {
    value: "default",
    label: "Default",
    description: "One list, newest first. The calm baseline.",
  },
  {
    value: "important",
    label: "Important first",
    description: "Mail your provider marked important rises to the top.",
  },
  {
    value: "unread",
    label: "Unread first",
    description: "Unread conversations sit above everything you have read.",
  },
  {
    value: "starred",
    label: "Starred first",
    description: "Starred messages lead the list.",
  },
  {
    value: "priority",
    label: "Priority Inbox",
    description: "Important and unread, then starred, then everything else.",
  },
  {
    value: "attachments",
    label: "Attachments first",
    description: "Messages with attachments lead the list.",
  },
];
