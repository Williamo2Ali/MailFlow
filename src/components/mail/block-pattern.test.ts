import { describe, expect, it } from "vitest";

import {
  domainOf,
  isValidAddress,
  isValidDomain,
  isPublicMailDomain,
  normalizeAddress,
  parseBlockInput,
  senderMatches,
} from "./block-pattern";

describe("normalizeAddress", () => {
  it("keeps only the address and lowercases it", () => {
    expect(normalizeAddress("  Sara Ali <Sara@Example.com> ")).toBe("sara@example.com");
    expect(normalizeAddress("sara@example.com")).toBe("sara@example.com");
    expect(normalizeAddress("   ")).toBeNull();
  });
});

describe("isValidAddress", () => {
  it("accepts one complete address", () => {
    expect(isValidAddress("name@example.com")).toBe(true);
    expect(isValidAddress("first.last+tag@sub.example.co.uk")).toBe(true);
    // A pasted display name is narrowed to the address first, exactly like
    // `normalize_address` then `parse_address` in Rust.
    expect(isValidAddress("Sara <sara@example.com>")).toBe(true);
  });

  it("refuses lists and incomplete addresses", () => {
    expect(isValidAddress("a@example.com, b@example.com")).toBe(false);
    expect(isValidAddress("sara")).toBe(false);
    expect(isValidAddress("@example.com")).toBe(false);
    expect(isValidAddress("sara@")).toBe(false);
    expect(isValidAddress("sara@example")).toBe(false);
  });

  it("refuses two @ signs", () => {
    // Matching reads the first `@`, so a second one would mean two things.
    expect(isValidAddress("a@b@example.com")).toBe(false);
  });
});

describe("isValidDomain", () => {
  it("accepts bare and @ forms", () => {
    expect(isValidDomain("example.com")).toBe(true);
    expect(isValidDomain("@example.com")).toBe(true);
    expect(isValidDomain("mail.example.co.uk")).toBe(true);
  });

  it("refuses fragments and separators", () => {
    expect(isValidDomain("example")).toBe(false);
    expect(isValidDomain("-example.com")).toBe(false);
    expect(isValidDomain("example..com")).toBe(false);
    expect(isValidDomain("example .com")).toBe(false);
    expect(isValidDomain("example@com")).toBe(false);
  });
});

describe("domainOf", () => {
  it("reads after the first @", () => {
    expect(domainOf("sara@example.com")).toBe("example.com");
    expect(domainOf("a@b@example.com")).toBe("b@example.com");
    expect(domainOf("sara")).toBe("");
  });
});

describe("parseBlockInput", () => {
  it("reads an address, an @domain, and a bare domain", () => {
    expect(parseBlockInput("Sara@Example.com")).toEqual({
      kind: "address",
      pattern: "sara@example.com",
    });
    expect(parseBlockInput("@Example.com")).toEqual({
      kind: "domain",
      pattern: "example.com",
    });
    expect(parseBlockInput("example.com")).toEqual({
      kind: "domain",
      pattern: "example.com",
    });
  });

  it("returns null for text that is not usable yet", () => {
    expect(parseBlockInput("")).toBeNull();
    expect(parseBlockInput("sara")).toBeNull();
    expect(parseBlockInput("sara@example")).toBeNull();
    expect(parseBlockInput("a@b@example.com")).toBeNull();
  });
});

describe("senderMatches", () => {
  const rules = [
    { kind: "address" as const, pattern: "trip@trip.com" },
    { kind: "domain" as const, pattern: "example.com" },
  ];

  it("matches an exact address and an exact domain", () => {
    expect(senderMatches("Trip@Trip.com", rules)).toBe(true);
    expect(senderMatches("sara@example.com", rules)).toBe(true);
  });

  it("does not match a subdomain or a sender with no @", () => {
    expect(senderMatches("alert@mail.example.com", rules)).toBe(false);
    expect(senderMatches("bademail", rules)).toBe(false);
  });
});

describe("isPublicMailDomain", () => {
  it("recognizes regional variants", () => {
    expect(isPublicMailDomain("gmail.com")).toBe(true);
    expect(isPublicMailDomain("yahoo.co.uk")).toBe(true);
    expect(isPublicMailDomain("outlook.sa")).toBe(true);
    expect(isPublicMailDomain("proton.me")).toBe(true);
  });

  it("leaves a company domain alone", () => {
    expect(isPublicMailDomain("trip.com")).toBe(false);
    expect(isPublicMailDomain("company.co")).toBe(false);
  });
});
