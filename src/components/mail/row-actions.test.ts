import { describe, expect, it } from "vitest";
import type { Mail } from "@/types/domain";
import { rowActionsFor, type RowActionContext, type RowActionId } from "./row-actions";

function mail(overrides: Partial<Mail> = {}): Mail {
  return {
    id: "acc_1:msg_1",
    accountId: "acc_1",
    sender: "Sender",
    address: "sender@example.com",
    initials: "S",
    subject: "Subject",
    preview: "Preview",
    time: "2026-11-30T10:00:00Z",
    unread: false,
    starred: false,
    important: false,
    blocked: false,
    attachment: false,
    labelIds: [],
    folder: "inbox",
    ...overrides,
  };
}

function context(overrides: Partial<RowActionContext> = {}): RowActionContext {
  return {
    archiveAvailable: true,
    archiveRunning: false,
    formatTime: (value) => `at ${value}`,
    ...overrides,
  };
}

function ids(folder: string, overrides: Partial<Mail> = {}): RowActionId[] {
  return rowActionsFor(mail({ folder, ...overrides }), context()).map((action) => action.id);
}

function action(folder: string, id: RowActionId, overrides: Partial<Mail> = {}, ctx = context()) {
  const found = rowActionsFor(mail({ folder, ...overrides }), ctx).find((item) => item.id === id);
  if (!found) throw new Error(`${id} is missing from ${folder}`);
  return found;
}

describe("rowActionsFor", () => {
  it.each([
    [
      "inbox",
      ["archive", "delete", "toggleRead", "toggleImportant", "toggleStar", "block", "backup"],
    ],
    ["archive", ["delete", "toggleRead", "toggleImportant", "toggleStar", "block", "backup"]],
    ["spam", ["delete", "toggleRead", "block", "backup"]],
    ["sent", ["delete", "toggleStar", "backup"]],
    ["drafts", ["delete"]],
    ["trash", ["delete", "backup"]],
  ])("gives %s the expected buttons in order", (folder, expected) => {
    expect(ids(folder)).toEqual(expected);
  });

  it("offers Block sender on mail that is not blocked yet", () => {
    expect(action("inbox", "block")).toMatchObject({ label: "Block sender", icon: "block" });
    expect(action("spam", "block").label).toBe("Block sender");
  });

  it("replaces the folder matrix with Unblock for a blocked message", () => {
    // Blocked mail normally sits in Spam, where the folder alone would offer
    // Block again.
    expect(ids("spam", { blocked: true })).toEqual(["unblock", "delete", "toggleRead"]);
    expect(action("spam", "unblock", { blocked: true })).toMatchObject({
      label: "Unblock sender",
      icon: "unblock",
    });
  });

  it("keeps Trash's own buttons for a blocked message in Trash", () => {
    // Trash is a place of its own; Blocked never lists what is in it.
    expect(ids("trash", { blocked: true })).toEqual(["delete", "backup"]);
  });

  it("returns nothing for an unknown folder", () => {
    expect(ids("mystery")).toEqual([]);
  });

  it("labels the read toggle from the message state", () => {
    expect(action("inbox", "toggleRead", { unread: true }).label).toBe("Mark as read");
    expect(action("inbox", "toggleRead", { unread: true }).icon).toBe("markRead");
    expect(action("inbox", "toggleRead", { unread: false }).label).toBe("Mark as unread");
    expect(action("inbox", "toggleRead", { unread: false }).icon).toBe("markUnread");
  });

  it("labels the star toggle and exposes its state", () => {
    const off = action("inbox", "toggleStar", { starred: false });
    expect(off.label).toBe("Star");
    expect(off.pressed).toBe(false);
    expect(off.stateClass).toBeUndefined();
    expect(action("inbox", "toggleStar", { starred: true })).toMatchObject({
      label: "Unstar",
      pressed: true,
      stateClass: "starred",
    });
  });

  it("labels the importance toggle and exposes its state", () => {
    const off = action("inbox", "toggleImportant", { important: false });
    expect(off.label).toBe("Mark as important");
    expect(off.pressed).toBe(false);
    expect(off.stateClass).toBeUndefined();
    expect(action("inbox", "toggleImportant", { important: true })).toMatchObject({
      label: "Remove importance",
      pressed: true,
      stateClass: "important",
    });
  });

  it("names the delete action differently inside Trash", () => {
    expect(action("trash", "delete").label).toBe("Delete permanently");
    expect(action("inbox", "delete").label).toBe("Delete");
  });

  it("separates the backup action from the rest", () => {
    expect(action("inbox", "backup").separated).toBe(true);
    expect(action("inbox", "archive").separated).toBeUndefined();
  });

  it("disables backup while a job is running", () => {
    expect(action("inbox", "backup", {}, context({ archiveRunning: true }))).toMatchObject({
      label: "A backup is already running",
      disabled: true,
    });
  });

  it("disables backup when the archive is not set up", () => {
    expect(action("inbox", "backup", {}, context({ archiveAvailable: false }))).toMatchObject({
      label: "Set up the archive first",
      disabled: true,
    });
  });

  it("disables backup when the message is already backed up", () => {
    expect(
      action("inbox", "backup", {}, context({ archivedAt: "2026-11-30T09:00:00Z" })),
    ).toMatchObject({
      label: "Backed up at 2026-11-30T09:00:00Z",
      disabled: true,
    });
  });

  it("leaves backup enabled otherwise", () => {
    const backup = action("inbox", "backup");
    expect(backup.label).toBe("Back up message");
    expect(backup.disabled).toBeUndefined();
  });
});
