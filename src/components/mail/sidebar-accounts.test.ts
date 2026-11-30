import { describe, expect, it } from "vitest";
import type { Account } from "@/types/domain";
import {
  SIDEBAR_ACCOUNT_LIMIT,
  pinnedAccounts,
  sidebarAccounts,
  toggleSidebarAccount,
} from "./sidebar-accounts";

function account(id: string): Account {
  return {
    id,
    email: `${id}@example.com`,
    name: id,
    kind: "google",
    type: "personal",
    unread: 0,
    needsReconnect: false,
  } as Account;
}

const two = [account("a"), account("b")];
const three = [account("a"), account("b"), account("c")];
const four = [account("a"), account("b"), account("c"), account("d")];
const ids = (list: Account[]) => list.map((item) => item.id);

describe("pinnedAccounts", () => {
  it("shows every account while they fit the limit", () => {
    expect(ids(pinnedAccounts(two, []))).toEqual(["a", "b"]);
    expect(ids(pinnedAccounts(three, []))).toEqual(["a", "b", "c"]);
    // A stored choice is ignored while there is nothing to choose between.
    expect(ids(pinnedAccounts(three, ["c"]))).toEqual(["a", "b", "c"]);
  });

  it("falls back to the first accounts until a choice is stored", () => {
    expect(ids(pinnedAccounts(four, []))).toEqual(["a", "b", "c"]);
  });

  it("keeps the chosen accounts in list order", () => {
    expect(ids(pinnedAccounts(four, ["d", "b"]))).toEqual(["b", "d"]);
  });

  it("ignores ids of accounts that are gone", () => {
    expect(ids(pinnedAccounts(four, ["b", "gone"]))).toEqual(["b"]);
  });

  it("falls back to the default when the stored ids match nothing", () => {
    expect(ids(pinnedAccounts(four, ["gone", "also-gone"]))).toEqual(["a", "b", "c"]);
  });
});

describe("sidebarAccounts", () => {
  it("adds the open account when the choice does not hold it", () => {
    expect(ids(sidebarAccounts(four, "d", []))).toEqual(["a", "b", "d"]);
  });

  it("leaves the rows alone when the open account is already there", () => {
    expect(ids(sidebarAccounts(four, "b", []))).toEqual(["a", "b", "c"]);
  });

  it("shows the default rows when the stored ids match nothing", () => {
    expect(ids(sidebarAccounts(four, "c", ["gone"]))).toEqual(["a", "b", "c"]);
  });
});

describe("toggleSidebarAccount", () => {
  it("writes the default rows when the first account is unpinned", () => {
    expect(toggleSidebarAccount(four, [], "a")).toEqual(["b", "c"]);
  });

  it("adds an account while there is room", () => {
    expect(toggleSidebarAccount(four, ["a"], "d")).toEqual(["a", "d"]);
  });

  it("refuses a fourth account instead of dropping another", () => {
    expect(toggleSidebarAccount(four, ["a", "b", "c"], "d")).toEqual(["a", "b", "c"]);
  });

  it("unpins an account from the default set", () => {
    const next = toggleSidebarAccount(four, [], "c");
    expect(next).toEqual(["a", "b"]);
    expect(next.length).toBeLessThan(SIDEBAR_ACCOUNT_LIMIT);
  });
});
