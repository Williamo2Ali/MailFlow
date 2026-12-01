import { describe, expect, it } from "vitest";
import type { Mail } from "@/types/domain";
import { groupBySender } from "./sender-groups";
import { applyGroupOrder, groupKeysOf, moveGroupKey } from "./sender-group-order";

let nextId = 0;

function mail(address: string): Mail {
  nextId += 1;
  return {
    id: `acc_1:msg_${nextId}`,
    accountId: "acc_1",
    sender: address,
    address,
    initials: "S",
    subject: "Subject",
    preview: "Preview",
    time: "10:00 AM",
    unread: false,
    starred: false,
    important: false,
    blocked: false,
    attachment: false,
    labelIds: [],
    folder: "inbox",
  };
}

const entries = groupBySender([
  mail("a@a.com"),
  mail("b@b.com"),
  mail("single@example.com"),
  mail("a@a.com"),
  mail("b@b.com"),
]);

describe("moveGroupKey", () => {
  it("moves a key before its target", () => {
    expect(moveGroupKey(["a", "b", "c"], "c", "a", false)).toEqual(["c", "a", "b"]);
  });

  it("moves a key after its target", () => {
    expect(moveGroupKey(["a", "b", "c"], "a", "b", true)).toEqual(["b", "a", "c"]);
  });

  it("ignores a drop on itself and an unknown target", () => {
    expect(moveGroupKey(["a", "b"], "a", "a", false)).toEqual(["a", "b"]);
    expect(moveGroupKey(["a", "b"], "a", "missing", false)).toEqual(["a", "b"]);
  });
});

describe("groupKeysOf", () => {
  it("lists only the group keys in display order", () => {
    expect(groupKeysOf(entries)).toEqual(["a@a.com", "b@b.com"]);
  });
});

describe("applyGroupOrder", () => {
  it("reorders group slots and leaves plain rows in place", () => {
    const ordered = applyGroupOrder(entries, ["b@b.com", "a@a.com"]);
    expect(ordered.map((entry) => (entry.kind === "group" ? entry.key : "row"))).toEqual([
      "b@b.com",
      "a@a.com",
      "row",
    ]);
  });

  it("ignores keys that are no longer in the list", () => {
    const ordered = applyGroupOrder(entries, ["gone@example.com"]);
    expect(ordered.map((entry) => (entry.kind === "group" ? entry.key : "row"))).toEqual([
      "a@a.com",
      "b@b.com",
      "row",
    ]);
  });

  it("appends new groups after the saved ones", () => {
    const ordered = applyGroupOrder(entries, ["b@b.com"]);
    expect(ordered.map((entry) => (entry.kind === "group" ? entry.key : "row"))).toEqual([
      "b@b.com",
      "a@a.com",
      "row",
    ]);
  });

  it("returns the list untouched without a saved order", () => {
    expect(applyGroupOrder(entries, undefined)).toBe(entries);
    expect(applyGroupOrder(entries, [])).toBe(entries);
  });
});
