/**
 * Sender-rule validation and matching for the interface and the browser mock.
 *
 * Rust is the authority for stored mail (`BLOCKED_MATCH` in `db/mod.rs`); this
 * file mirrors it so the preview and the dialogs say the same thing. Both read
 * the domain after the **first** `@`, and both reject an address with two of
 * them, so a rule can never mean two different things.
 */

export type BlockRule = {
  kind: "address" | "domain";
  /** Lowercase; a domain has no leading `@`. */
  pattern: string;
};

/**
 * The first label of a consumer mailbox domain. Blocking one of these would
 * hide mail from everybody at that provider, so the dialogs refuse it.
 */
const PUBLIC_MAIL_DOMAINS = new Set([
  "gmail",
  "googlemail",
  "outlook",
  "hotmail",
  "live",
  "msn",
  "yahoo",
  "ymail",
  "icloud",
  "me",
  "proton",
  "protonmail",
  "aol",
  "gmx",
  "zoho",
  "yandex",
  "qq",
  "163",
]);

const FORBIDDEN = /[<>",;\\]/;

/** `"Name <A@B.com>"` → `"a@b.com"`; `null` when nothing is left. */
export function normalizeAddress(raw: string): string | null {
  const trimmed = raw.trim();
  const open = trimmed.lastIndexOf("<");
  const close = trimmed.lastIndexOf(">");
  const value = open >= 0 && close > open ? trimmed.slice(open + 1, close).trim() : trimmed;
  const address = value.toLowerCase();
  return address ? address : null;
}

/** The domain part of an address: everything after the first `@`. */
export function domainOf(address: string): string {
  const at = address.indexOf("@");
  return at < 0 ? "" : address.slice(at + 1);
}

/** Whether a normalized address can become an address rule. */
export function isValidAddress(raw: string): boolean {
  const address = normalizeAddress(raw);
  if (!address || address.length > 254) return false;
  if (/\s/.test(address) || FORBIDDEN.test(address)) return false;

  const parts = address.split("@");
  if (parts.length !== 2) return false;
  const [local, domain] = parts;
  if (!local || !domain) return false;
  if (!/^[a-z0-9._%+-]+$/.test(local)) return false;

  return isValidDomain(domain);
}

/** Whether a normalized domain can become a domain rule. */
export function isValidDomain(raw: string): boolean {
  const domain = raw.trim().replace(/^@+/, "").toLowerCase();
  if (!domain || domain.length > 253) return false;
  if (/\s/.test(domain) || FORBIDDEN.test(domain) || domain.includes("@")) return false;
  if (!domain.includes(".") || domain.startsWith(".") || domain.endsWith(".")) return false;
  if (domain.includes("..")) return false;
  if (
    !domain.split(".").every((label) => label && !label.startsWith("-") && !label.endsWith("-"))
  ) {
    return false;
  }

  return /^[a-z0-9.-]+$/.test(domain);
}

/**
 * Reads what a person typed into the manual dialog: an address, `@domain`, or a
 * bare domain. `null` means the text is not usable yet.
 */
export function parseBlockInput(raw: string): BlockRule | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  // A leading `@` can only mean a domain; an address always has text before it.
  if (!trimmed.startsWith("@") && trimmed.includes("@")) {
    const address = normalizeAddress(trimmed);
    if (!address || !isValidAddress(address)) return null;
    return { kind: "address", pattern: address };
  }

  const domain = trimmed.replace(/^@+/, "").toLowerCase();
  if (!isValidDomain(domain)) return null;
  return { kind: "domain", pattern: domain };
}

/** Whether one sender address is hidden by any of these rules. */
export function senderMatches(address: string, rules: BlockRule[]): boolean {
  const value = address.trim().toLowerCase();
  const domain = domainOf(value);
  return rules.some((rule) =>
    rule.kind === "address" ? value === rule.pattern : domain !== "" && domain === rule.pattern,
  );
}

/** Whether a domain belongs to a public mailbox provider. */
export function isPublicMailDomain(domain: string): boolean {
  const first = domain.trim().replace(/^@+/, "").toLowerCase().split(".")[0] ?? "";
  return PUBLIC_MAIL_DOMAINS.has(first);
}
