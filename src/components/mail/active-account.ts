/**
 * The account the window last showed.
 *
 * Kept beside the other preferences, but in its own module so the preferences
 * file keeps exporting only components and hooks. A blocked storage must never
 * break switching accounts: every read and write falls back quietly.
 */
const ACTIVE_ACCOUNT_KEY = "mailflow.active-account";

/** The stored account id, or "" so the first account is used instead. */
export function readStoredAccount(): string {
  try {
    return window.localStorage.getItem(ACTIVE_ACCOUNT_KEY) ?? "";
  } catch {
    return "";
  }
}

/** Remembers the account a switch chose; a removed one falls back to the first. */
export function writeStoredAccount(accountId: string): void {
  try {
    window.localStorage.setItem(ACTIVE_ACCOUNT_KEY, accountId);
  } catch {
    // A blocked storage must not break switching accounts.
  }
}
