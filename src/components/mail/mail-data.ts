import type { Account, Mail } from "@/types/domain";

/**
 * Bundled sample data used while no account is connected.
 * Presentation-only: it must never trigger a network request.
 */

export const accounts: Account[] = [
  {
    id: "acc_gmail",
    kind: "google",
    email: "william@gmail.com",
    name: "Gmail",
    unread: 12,
    needsReconnect: false,
    type: "personal",
  },
  {
    id: "acc_outlook",
    kind: "microsoft",
    email: "william@outlook.com",
    name: "Outlook",
    unread: 8,
    needsReconnect: false,
    type: "work",
  },
];

export type { Mail } from "@/types/domain";

const sampleMessages: (Omit<Mail, "labelIds" | "important" | "blocked"> & {
  important?: boolean;
})[] = [
  {
    id: "1",
    accountId: "acc_gmail",
    sender: "Sarah Johnson",
    address: "sarah@formstudio.co",
    initials: "SJ",
    tone: "rose",
    subject: "Website redesign — ready for review",
    preview: "Hi William, I’m excited to share the latest designs…",
    time: "10:42 AM",
    unread: true,
    starred: false,
    important: true,
    attachment: true,
    label: "Design",
    folder: "inbox",
  },
  {
    id: "2",
    accountId: "acc_outlook",
    sender: "Alex Morgan",
    address: "alex@acme.co",
    initials: "AM",
    tone: "blue",
    subject: "A quick catch-up this week?",
    preview: "Hey William! Hope your week is off to a great…",
    time: "10:18 AM",
    unread: true,
    starred: true,
    attachment: false,
    label: "Work",
    folder: "sent",
  },
  {
    id: "3",
    accountId: "acc_gmail",
    sender: "Notion",
    address: "team@email.notion.so",
    initials: "N",
    tone: "brand",
    subject: "Your workspace, a little more connected",
    preview: "The small improvements that make a big difference.",
    time: "9:56 AM",
    unread: true,
    starred: false,
    attachment: false,
    folder: "spam",
  },
  {
    id: "4",
    accountId: "acc_outlook",
    sender: "Emily Chen",
    address: "emily@acme.co",
    initials: "EC",
    tone: "lilac",
    subject: "Q4 marketing report is here",
    preview: "Hi team, sharing our performance highlights and…",
    time: "9:30 AM",
    unread: true,
    starred: false,
    important: true,
    attachment: true,
    label: "Work",
    folder: "inbox",
  },
  {
    id: "6",
    accountId: "acc_gmail",
    sender: "Figma",
    address: "updates@figma.com",
    initials: "F",
    tone: "lilac",
    subject: "A few things we think you’ll love",
    preview: "Your monthly dose of design inspiration is here.",
    time: "8:45 AM",
    unread: false,
    starred: false,
    attachment: false,
    folder: "spam",
  },
  {
    id: "7",
    accountId: "acc_outlook",
    sender: "Michael Davis",
    address: "michael@acme.co",
    initials: "MD",
    tone: "blue",
    subject: "Invoice #1042 — November 2026",
    preview: "Please find the invoice attached for this month’s…",
    time: "Yesterday",
    unread: false,
    starred: true,
    attachment: true,
    label: "Work",
    folder: "sent",
  },
  {
    id: "8",
    accountId: "acc_gmail",
    sender: "Linear",
    address: "notifications@linear.app",
    initials: "L",
    tone: "brand",
    subject: "Your team’s week, at a glance",
    preview: "12 issues completed. 3 projects moved forward.",
    time: "Yesterday",
    unread: false,
    starred: false,
    attachment: false,
    folder: "inbox",
  },
  {
    id: "9",
    accountId: "acc_gmail",
    sender: "Olivia Parker",
    address: "olivia@formstudio.co",
    initials: "OP",
    tone: "rose",
    subject: "Brand guidelines — final files",
    preview: "Everything is wrapped up and ready to share.",
    time: "Yesterday",
    unread: true,
    starred: false,
    attachment: true,
    label: "Design",
    folder: "inbox",
  },
];

/**
 * Sample messages with label ids derived from their display label, so the
 * browser preview exercises the same label filtering as the desktop build.
 * `labelIds` holds provider ids, matching what Gmail returns.
 */
export const messages: Mail[] = sampleMessages.map((message) => ({
  ...message,
  important: message.important ?? false,
  blocked: false,
  labelIds: message.label ? [`label_${message.label}`] : [],
}));
