import type { ListEntry, SenderGroup } from "./sender-groups";

/**
 * A person's custom order for sender groups, per list scope.
 *
 * Dragging a header is a view preference only: nothing here reaches a provider
 * or the database. The order is keyed by `account|folder` (plus the Priority
 * section) and stores sender keys, so a group that disappears and returns keeps
 * its place when it comes back.
 */
export type GroupOrder = Record<string, string[]>;

const STORAGE_KEY = "mailflow.group-order";

/** Reads the saved order, ignoring anything malformed or from an older shape. */
export function readGroupOrder(): GroupOrder {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const order: GroupOrder = {};
    for (const [scope, keys] of Object.entries(parsed)) {
      if (Array.isArray(keys) && keys.every((key) => typeof key === "string")) {
        order[scope] = keys;
      }
    }
    return order;
  } catch {
    return {};
  }
}

/** Saves the order; blocked storage must not break the list. */
export function writeGroupOrder(order: GroupOrder) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(order));
  } catch {
    // A blocked storage must not break the interface.
  }
}

/** The group keys of one entry list, in the order they are drawn. */
export function groupKeysOf(entries: ListEntry[]): string[] {
  return entries
    .filter((entry): entry is SenderGroup => entry.kind === "group")
    .map((entry) => entry.key);
}

/**
 * Moves one key before or after another. Unknown keys leave the list as it was,
 * so a stale saved order can never hide a group.
 */
export function moveGroupKey(
  keys: string[],
  dragged: string,
  target: string,
  after: boolean,
): string[] {
  if (dragged === target) return keys;
  const without = keys.filter((key) => key !== dragged);
  const targetIndex = without.indexOf(target);
  if (targetIndex < 0) return keys;
  const insertAt = after ? targetIndex + 1 : targetIndex;
  return [...without.slice(0, insertAt), dragged, ...without.slice(insertAt)];
}

/**
 * Replaces group slots with groups in the saved order. Plain rows keep their
 * positions, so the list's skeleton and the date dividers stay where they were;
 * groups the order does not know yet follow the known ones in their own order.
 */
export function applyGroupOrder(entries: ListEntry[], order: string[] | undefined): ListEntry[] {
  if (!order || order.length === 0) return entries;
  const groups = new Map<string, SenderGroup>();
  for (const entry of entries) {
    if (entry.kind === "group") groups.set(entry.key, entry);
  }
  const known = order.filter((key) => groups.has(key));
  const unknown = [...groups.keys()].filter((key) => !order.includes(key));
  const ordered = [...known, ...unknown];
  let next = 0;
  return entries.map((entry) => {
    if (entry.kind !== "group") return entry;
    const key = ordered[next];
    next += 1;
    return (key ? groups.get(key) : undefined) ?? entry;
  });
}
