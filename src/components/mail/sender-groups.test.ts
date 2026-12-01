import { describe, expect, it } from "vitest";
import type { Mail } from "@/types/domain";
import {
  MIN_GROUP_SIZE,
  anchorOf,
  groupBySender,
  groupKeyByMessageId,
  senderKey,
  shownMessages,
  type ListEntry,
} from "./sender-groups";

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

function many(count: number, overrides: Partial<Mail> = {}): Mail[] {
  return Array.from({ length: count }, () => mail(overrides));
}

function groupOf(entries: ListEntry[], key: string) {
  const found = entries.find((entry) => entry.kind === "group" && entry.key === key);
  if (!found || found.kind !== "group") throw new Error(`no group for ${key}`);
  return found;
}

describe("senderKey", () => {
  it("lowercases the address and trims the spaces", () => {
    expect(senderKey(mail({ address: "  Trip.com@Newsletter.Trip.com  " }))).toBe(
      "trip.com@newsletter.trip.com",
    );
  });

  it("takes the address out of a full From header", () => {
    expect(senderKey(mail({ address: "Trip.com <Trip.com@newsletter.trip.com>" }))).toBe(
      "trip.com@newsletter.trip.com",
    );
  });

  it("falls back to the sender name when the address is empty", () => {
    expect(senderKey(mail({ address: "   ", sender: "  Trip.com " }))).toBe("trip.com");
  });

  it("returns null when there is no identity at all", () => {
    expect(senderKey(mail({ address: "", sender: "" }))).toBeNull();
  });
});

describe("senderKey in site mode", () => {
  it("reduces a subdomain to the site", () => {
    expect(senderKey(mail({ address: "Trip.com@newsletter.trip.com" }), "site")).toBe("trip.com");
    expect(senderKey(mail({ address: "hello@trip.com" }), "site")).toBe("trip.com");
  });

  it("keeps the label before a country-code suffix", () => {
    expect(senderKey(mail({ address: "a@a.b.co.uk" }), "site")).toBe("b.co.uk");
    expect(senderKey(mail({ address: "a@mail.google.co.jp" }), "site")).toBe("google.co.jp");
  });

  it("does not break an address without an @", () => {
    expect(senderKey(mail({ address: "no-at-here" }), "site")).toBe("no-at-here");
  });

  it("still falls back to the name when the address is empty", () => {
    expect(senderKey(mail({ address: " ", sender: "Trip.com" }), "site")).toBe("trip.com");
  });

  it("groups two addresses at one site together", () => {
    const entries = groupBySender(
      [
        mail({ address: "newsletter@trip.com" }),
        mail({ address: "deals@newsletter.trip.com" }),
        mail({ address: "other@example.com" }),
      ],
      MIN_GROUP_SIZE,
      "site",
    );
    expect(entries.filter((entry) => entry.kind === "group")).toHaveLength(1);
    expect(groupOf(entries, "trip.com").messages).toHaveLength(2);
  });
});

describe("groupBySender", () => {
  it("groups the repeated senders and keeps the singles as rows", () => {
    const messages = [
      ...many(20, { address: "Trip.com@newsletter.trip.com", sender: "Trip.com" }),
      ...many(5, { address: "donotreply@match.indeed.com", sender: "Indeed" }),
      mail({ address: "one@example.com" }),
      mail({ address: "two@example.com" }),
      mail({ address: "three@example.com" }),
    ];

    const entries = groupBySender(messages);

    expect(entries.filter((entry) => entry.kind === "group")).toHaveLength(2);
    expect(entries.filter((entry) => entry.kind === "message")).toHaveLength(3);
    expect(groupOf(entries, "trip.com@newsletter.trip.com").messages).toHaveLength(20);
    expect(groupOf(entries, "donotreply@match.indeed.com").messages).toHaveLength(5);
  });

  it("puts a group where its first message was and keeps the member order", () => {
    const first = mail({ address: "team@linear.app", subject: "One" });
    const single = mail({ address: "other@example.com", subject: "Other" });
    const second = mail({ address: "team@linear.app", subject: "Two" });
    const third = mail({ address: "team@linear.app", subject: "Three" });

    const entries = groupBySender([first, single, second, third]);

    expect(entries.map((entry) => entry.kind)).toEqual(["group", "message"]);
    expect(groupOf(entries, "team@linear.app").messages.map((m) => m.subject)).toEqual([
      "One",
      "Two",
      "Three",
    ]);
    expect(anchorOf(entries[0] as ListEntry).subject).toBe("One");
  });

  it("leaves a sender with one message as a plain row", () => {
    const entries = groupBySender([mail({ address: "alone@example.com" })]);
    expect(entries).toEqual([{ kind: "message", message: expect.any(Object) }]);
    expect(MIN_GROUP_SIZE).toBe(2);
  });

  it("never groups messages with no identity, even when they repeat", () => {
    const anonymous = [
      mail({ address: "", sender: "" }),
      mail({ address: "", sender: "" }),
      mail({ address: "", sender: "" }),
    ];
    const entries = groupBySender(anonymous);
    expect(entries).toHaveLength(3);
    expect(entries.every((entry) => entry.kind === "message")).toBe(true);
  });

  it("counts only unread members", () => {
    const entries = groupBySender([
      mail({ address: "team@linear.app", unread: true }),
      mail({ address: "team@linear.app", unread: false }),
      mail({ address: "team@linear.app", unread: true }),
    ]);
    expect(groupOf(entries, "team@linear.app").unread).toBe(2);
  });

  it("groups different display names that share one address", () => {
    const entries = groupBySender([
      mail({ address: "same@example.com", sender: "Same One" }),
      mail({ address: "SAME@example.com", sender: "Same Two" }),
    ]);
    expect(entries).toHaveLength(1);
    expect(entries[0]?.kind).toBe("group");
  });

  it("returns an empty list for an empty input", () => {
    expect(groupBySender([])).toEqual([]);
  });

  it("honours a larger minimum size", () => {
    const entries = groupBySender(many(3, { address: "three@example.com" }), 4);
    expect(entries.every((entry) => entry.kind === "message")).toBe(true);
  });
});

describe("shownMessages", () => {
  const entries = groupBySender([
    mail({ address: "team@linear.app" }),
    mail({ address: "team@linear.app" }),
    mail({ address: "alone@example.com" }),
  ]);

  it("hides the members of a collapsed group", () => {
    const shown = shownMessages(entries, () => false);
    expect(shown).toHaveLength(1);
    expect(shown[0]?.address).toBe("alone@example.com");
  });

  it("shows the members of an open group in their list order", () => {
    const shown = shownMessages(entries, (key) => key === "team@linear.app");
    expect(shown).toHaveLength(3);
    expect(shown.slice(0, 2).every((m) => m.address === "team@linear.app")).toBe(true);
  });
});

describe("groupKeyByMessageId", () => {
  it("maps every member and skips plain rows", () => {
    const single = mail({ address: "alone@example.com" });
    const entries = groupBySender([
      mail({ address: "team@linear.app" }),
      single,
      mail({ address: "team@linear.app" }),
    ]);
    const map = groupKeyByMessageId(entries);

    expect(map.size).toBe(2);
    expect(map.has(single.id)).toBe(false);
    expect([...map.values()]).toEqual(["team@linear.app", "team@linear.app"]);
  });
});
