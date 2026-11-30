import type { Account } from "@/types/domain";

/**
 * The sidebar keeps this many account rows; the rest wait behind All accounts.
 *
 * With no more accounts than this, every account is shown and the choice in
 * "Your accounts" is never needed.
 */
export const SIDEBAR_ACCOUNT_LIMIT = 3;

/**
 * The accounts the stored choice selects, before the open account is forced in.
 *
 * An empty choice means the default: the first accounts in the list, which is
 * what the sidebar did before the choice existed. Ids that no longer belong to
 * a connected account are ignored, so removing an account never leaves a hole.
 */
export function pinnedAccounts(accounts: Account[], pinned: string[]): Account[] {
  if (accounts.length <= SIDEBAR_ACCOUNT_LIMIT) return accounts;

  const chosen = pinned.length
    ? accounts.filter((account) => pinned.includes(account.id))
    : [];
  // A stored list that matches no connected account (they were all removed)
  // falls back to the default instead of leaving the sidebar empty.
  const rows = chosen.length ? chosen : accounts.slice(0, SIDEBAR_ACCOUNT_LIMIT);

  return rows.slice(0, SIDEBAR_ACCOUNT_LIMIT);
}

/**
 * The rows the sidebar may show.
 *
 * The open account is never hidden: when it is not one of the chosen rows it
 * takes the last place, so the sidebar cannot claim an account is selected
 * while showing a different set.
 */
export function sidebarAccounts(
  accounts: Account[],
  activeId: string,
  pinned: string[],
): Account[] {
  const head = pinnedAccounts(accounts, pinned);
  if (head.some((account) => account.id === activeId)) return head;

  const active = accounts.find((account) => account.id === activeId);
  return active ? [...head.slice(0, SIDEBAR_ACCOUNT_LIMIT - 1), active] : head;
}

/**
 * The stored list after one pin toggle.
 *
 * The first toggle writes the rows that were showing anyway, so the stored
 * value is always the whole choice rather than a patch on a default. A full
 * sidebar refuses the new account instead of silently dropping another one.
 */
export function toggleSidebarAccount(accounts: Account[], pinned: string[], id: string): string[] {
  const shown = pinnedAccounts(accounts, pinned).map((account) => account.id);

  if (shown.includes(id)) return shown.filter((value) => value !== id);
  if (shown.length >= SIDEBAR_ACCOUNT_LIMIT) return shown;
  return [...shown, id];
}
