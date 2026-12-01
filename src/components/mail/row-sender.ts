/**
 * What a list row calls its "sender".
 *
 * Received mail belongs to the person in `sender`/`address`. Sent mail and
 * drafts belong to the account owner, so the row leads with the `To` header
 * instead: the list must answer "who is this about", and for a sent message
 * that is the recipient, never the owner who sent it.
 *
 * These rules are shared by the row, its search, and its sorting, so they live
 * here rather than inside `inbox.tsx`.
 */

export type RowSender = {
  /** The name the row shows. */
  name: string;
  /** Initials for the avatar, empty when the row keeps the message's own. */
  initials: string;
  /** True when the row names a recipient rather than the message's sender. */
  recipient: boolean;
  /** How many more recipients the `To` header holds. */
  extra: number;
};

/** Splits a `To` header on commas and semicolons outside quotes and brackets. */
export function splitRecipients(value: string | undefined): string[] {
  const out: string[] = [];
  let current = "";
  let quoted = false;
  let angled = false;

  for (const character of value ?? "") {
    if (character === '"') quoted = !quoted;
    else if (character === "<" && !quoted) angled = true;
    else if (character === ">" && !quoted) angled = false;

    if ((character === "," || character === ";") && !quoted && !angled) {
      if (current.trim()) out.push(current.trim());
      current = "";
      continue;
    }
    current += character;
  }

  if (current.trim()) out.push(current.trim());
  return out;
}

/** `Name <a@b>` → `Name`; a bare address stays as it is. */
function displayNameOf(token: string): string {
  const trimmed = token.trim();
  const opening = trimmed.lastIndexOf("<");
  const closing = trimmed.endsWith(">") ? trimmed.length - 1 : -1;
  const address =
    opening > -1 ? trimmed.slice(opening + 1, closing > opening ? closing : undefined).trim() : "";
  const before = opening > -1 ? trimmed.slice(0, opening).trim() : trimmed;
  const name = before.replace(/^"(.*)"$/s, "$1").trim();
  return name || address || trimmed;
}

/** Two letters from the name, else the first letter of the address. */
export function initialsOf(value: string): string {
  const words = value
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => Array.from(word).find((character) => /[\p{L}\p{N}]/u.test(character)))
    .filter((letter): letter is string => Boolean(letter));

  if (words.length > 0) return words.join("").toUpperCase();

  const first = Array.from(value).find((character) => /[\p{L}\p{N}]/u.test(character));
  return first ? first.toUpperCase() : "?";
}

/** The display name of the first `To` entry, or "" when there is none. */
export function firstRecipient(recipients: string | undefined): string {
  const [first] = splitRecipients(recipients);
  return first ? displayNameOf(first) : "";
}

/**
 * The name a row shows: the first recipient for sent mail and drafts (falling
 * back to the owner when the header is unknown), the sender for everything else.
 */
export function rowSender(mail: {
  folder: string;
  sender: string;
  recipients?: string | null | undefined;
}): RowSender {
  const outgoing = mail.folder === "sent" || mail.folder === "drafts";
  const recipient = outgoing ? firstRecipient(mail.recipients ?? "") : "";

  if (!recipient) {
    return { name: mail.sender, initials: "", recipient: false, extra: 0 };
  }

  return {
    name: recipient,
    initials: initialsOf(recipient),
    recipient: true,
    extra: Math.max(0, splitRecipients(mail.recipients ?? "").length - 1),
  };
}
