import { describe, expect, it } from "vitest";

import { firstRecipient, initialsOf, rowSender, splitRecipients } from "./row-sender";

describe("splitRecipients", () => {
  it("splits a normal To header", () => {
    expect(splitRecipients("William Alali <w@example.com>, sara@example.com")).toEqual([
      "William Alali <w@example.com>",
      "sara@example.com",
    ]);
  });

  it("keeps a quoted comma and a bracketed address whole", () => {
    expect(splitRecipients('"Doe, John" <john@example.com>; a@example.com')).toEqual([
      '"Doe, John" <john@example.com>',
      "a@example.com",
    ]);
  });

  it("ignores empty entries", () => {
    expect(splitRecipients(" , a@example.com, ")).toEqual(["a@example.com"]);
    expect(splitRecipients(undefined)).toEqual([]);
  });
});

describe("firstRecipient", () => {
  it("reads the display name before the brackets", () => {
    expect(firstRecipient('"William Alali" <w@example.com>, other@example.com')).toBe(
      "William Alali",
    );
  });

  it("falls back to the address when there is no name", () => {
    expect(firstRecipient("w@example.com")).toBe("w@example.com");
    expect(firstRecipient("")).toBe("");
  });
});

describe("initialsOf", () => {
  it("takes the first letter of the first two words", () => {
    expect(initialsOf("William Alali")).toBe("WA");
    expect(initialsOf("sara")).toBe("S");
  });

  it("never returns nothing", () => {
    expect(initialsOf("")).toBe("?");
  });
});

describe("rowSender", () => {
  it("keeps the sender for received mail", () => {
    expect(rowSender({ folder: "inbox", sender: "Sara", recipients: "me@example.com" }).name).toBe(
      "Sara",
    );
  });

  it("names the recipient for sent mail and drafts", () => {
    const sent = rowSender({
      folder: "sent",
      sender: "William Ali",
      recipients: "Hiring Team <jobs@example.com>, finance@example.com",
    });
    expect(sent.name).toBe("Hiring Team");
    expect(sent.initials).toBe("HT");
    expect(sent.recipient).toBe(true);
    expect(sent.extra).toBe(1);

    expect(rowSender({ folder: "drafts", sender: "William Ali", recipients: "a@b.com" }).name).toBe(
      "a@b.com",
    );
  });

  it("falls back to the owner when the To header is unknown", () => {
    const sent = rowSender({ folder: "sent", sender: "William Ali", recipients: "" });
    expect(sent).toEqual({ name: "William Ali", initials: "", recipient: false, extra: 0 });
  });
});
