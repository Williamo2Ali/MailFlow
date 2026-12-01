import { describe, expect, it } from "vitest";
import type { Mail } from "@/types/domain";
import { sidebarFolderName, splitAlerts } from "./notification-utils";

let nextId = 0;

function mail(overrides: Partial<Mail> = {}): Mail {
  nextId += 1;
  return {
    id: `acc_1:msg_${nextId}`,
    accountId: "acc_1",
    sender: "Sender",
    address: "sender@example.com",
    initials: "S",
    subject: "Subject",
    preview: "Preview",
    time: "10:00 AM",
    unread: true,
    starred: false,
    important: false,
    blocked: false,
    attachment: false,
    labelIds: [],
    folder: "inbox",
    ...overrides,
  };
}

describe("splitAlerts", () => {
  it("splits unread Inbox and Spam mail and counts both", () => {
    const inbox = [mail(), mail()];
    const spam = [mail({ folder: "spam" })];
    const result = splitAlerts([...inbox, ...spam]);

    expect(result.inbox).toHaveLength(2);
    expect(result.spam).toHaveLength(1);
    expect(result.all).toHaveLength(3);
  });

  it("ignores read mail and every other folder", () => {
    const result = splitAlerts([
      mail({ unread: false }),
      mail({ folder: "sent" }),
      mail({ folder: "drafts" }),
      mail({ folder: "archive" }),
      mail({ folder: "trash" }),
      mail({ folder: "spam" }),
    ]);

    expect(result.inbox).toHaveLength(0);
    expect(result.spam).toHaveLength(1);
    expect(result.all.map((message) => message.folder)).toEqual(["spam"]);
  });

  it("keeps Inbox rows before Spam rows", () => {
    const result = splitAlerts([
      mail({ id: "acc_1:spam", folder: "spam" }),
      mail({ id: "acc_1:inbox", folder: "inbox" }),
    ]);

    expect(result.all.map((message) => message.id)).toEqual(["acc_1:inbox", "acc_1:spam"]);
  });

  it("returns empty lists when there is no unread mail", () => {
    const result = splitAlerts([mail({ unread: false })]);

    expect(result).toEqual({ inbox: [], spam: [], all: [] });
  });

  it("leaves blocked mail out of every count", () => {
    // The person already said they never want to hear from this sender.
    const result = splitAlerts([
      mail({ blocked: true }),
      mail({ folder: "spam", blocked: true }),
      mail(),
    ]);

    expect(result.inbox).toHaveLength(1);
    expect(result.spam).toHaveLength(0);
    expect(result.all).toHaveLength(1);
  });
});

describe("sidebarFolderName", () => {
  it("capitalises the known folders", () => {
    expect(sidebarFolderName("inbox")).toBe("Inbox");
    expect(sidebarFolderName("spam")).toBe("Spam");
    expect(sidebarFolderName("blocked")).toBe("Blocked");
    expect(sidebarFolderName("trash")).toBe("Trash");
  });

  it("falls back to Inbox for an unknown folder", () => {
    expect(sidebarFolderName("label:Label_12")).toBe("Inbox");
    expect(sidebarFolderName("")).toBe("Inbox");
  });
});
