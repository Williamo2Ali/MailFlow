import type { Mail } from "@/types/domain";

/**
 * Pure grouping for the message list.
 *
 * The list can show one collapsible header per sender instead of one row per
 * message. Everything here is data in, data out: no React, no provider calls,
 * no storage. `InboxView` only wires the results into the list, so the rules
 * stay testable and `inbox.tsx` does not grow another block of logic.
 */

/** A sender needs at least this many messages in the view to become a group. */
export const MIN_GROUP_SIZE = 2;

/** Group by the full address (default) or by the site part of it. */
export type SenderKeyMode = "address" | "site";

/** A run of messages from one sender, shown under one collapsible header. */
export type SenderGroup = {
  kind: "group";
  /** Unique inside one list scope; used for the open/closed state. */
  key: string;
  /** The messages in the list's own order (the newest first by default). */
  messages: Mail[];
  unread: number;
};

export type ListEntry = { kind: "message"; message: Mail } | SenderGroup;

/**
 * The registrable-looking part of an address: `newsletter.trip.com` and
 * `trip.com` both become `trip.com`, and `a.b.co.uk` becomes `b.co.uk`.
 *
 * This is a deliberate approximation, not a public-suffix list: it keeps the
 * last two labels, or three when the last is a two-letter country code and the
 * label before it is short (`co`, `com`, `org`, `net`, `ac`, `gov`, …). It is
 * only used for grouping, never for security or identity.
 */
function siteOf(address: string): string {
  const at = address.lastIndexOf("@");
  if (at < 0) return address;
  const labels = address
    .slice(at + 1)
    .replace(/\.+$/, "")
    .split(".")
    .filter(Boolean);
  if (labels.length <= 2) return labels.join(".");
  const last = labels[labels.length - 1] ?? "";
  const previous = labels[labels.length - 2] ?? "";
  const take = last.length === 2 && previous.length <= 3 ? 3 : 2;
  return labels.slice(-take).join(".");
}

/**
 * Who sent this: the address, lowercased; the name if there is no address.
 *
 * In `site` mode the address is reduced to its site, so several addresses at
 * one domain collapse together. `null` means the message has no identity at
 * all, so it must never join a group: two different unknown senders are not the
 * same person.
 */
export function senderKey(message: Mail, mode: SenderKeyMode = "address"): string | null {
  const raw = message.address.trim();
  // `Name <address>` is rare here (Rust already splits it), but a stored row
  // from another provider can still carry the whole header.
  const start = raw.lastIndexOf("<");
  const end = raw.lastIndexOf(">");
  const address = (end > start && start >= 0 ? raw.slice(start + 1, end) : raw)
    .trim()
    .toLowerCase();
  if (address) return mode === "site" ? siteOf(address) : address;

  const name = message.sender.trim().toLowerCase();
  return name || null;
}

/**
 * Turns a flat, already-sorted list into entries. A group sits where its first
 * message sat, so the person's sort order is kept; senders with fewer than
 * `minSize` messages stay plain rows.
 */
export function groupBySender(
  messages: Mail[],
  minSize = MIN_GROUP_SIZE,
  mode: SenderKeyMode = "address",
): ListEntry[] {
  // One pass to count, one pass to emit: O(n), and no nested scan per message.
  const counts = new Map<string, number>();
  const keys = new Map<string, string>();
  for (const message of messages) {
    const key = senderKey(message, mode);
    if (!key) continue;
    keys.set(message.id, key);
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }

  const groups = new Map<string, SenderGroup>();
  const entries: ListEntry[] = [];

  for (const message of messages) {
    const key = keys.get(message.id);
    if (!key || (counts.get(key) ?? 0) < minSize) {
      entries.push({ kind: "message", message });
      continue;
    }

    const existing = groups.get(key);
    if (existing) {
      existing.messages.push(message);
      if (message.unread) existing.unread += 1;
      continue;
    }

    const group: SenderGroup = {
      kind: "group",
      key,
      messages: [message],
      unread: message.unread ? 1 : 0,
    };
    groups.set(key, group);
    entries.push(group);
  }

  return entries;
}

/** Messages that are on screen: plain rows plus members of open groups. */
export function shownMessages(entries: ListEntry[], isOpen: (key: string) => boolean): Mail[] {
  const shown: Mail[] = [];
  for (const entry of entries) {
    if (entry.kind === "message") {
      shown.push(entry.message);
    } else if (isOpen(entry.key)) {
      shown.push(...entry.messages);
    }
  }
  return shown;
}

/** Which group (if any) holds a message; used to open it when selected. */
export function groupKeyByMessageId(entries: ListEntry[]): Map<string, string> {
  const map = new Map<string, string>();
  for (const entry of entries) {
    if (entry.kind !== "group") continue;
    for (const message of entry.messages) map.set(message.id, entry.key);
  }
  return map;
}

/**
 * The message a date divider is computed from: the entry's first message in
 * list order, which is the newest one under the default sort.
 */
export function anchorOf(entry: ListEntry): Mail {
  if (entry.kind === "message") return entry.message;
  const first = entry.messages[0];
  if (!first) throw new Error("a sender group always holds at least one message");
  return first;
}
