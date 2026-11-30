import { describe, expect, it } from "vitest";

import { canPreview } from "./attachment-utils";

describe("canPreview", () => {
  it("accepts the extensions Rust knows how to render", () => {
    expect(canPreview("notes.txt")).toBe(true);
    expect(canPreview("README.md")).toBe(true);
    expect(canPreview("photo.PNG")).toBe(true);
    expect(canPreview("report.pdf")).toBe(true);
    expect(canPreview("sheet.xlsx")).toBe(true);
    expect(canPreview("backup.tar")).toBe(true);
  });

  it("refuses executables and unknown files", () => {
    expect(canPreview("setup.exe")).toBe(false);
    expect(canPreview("script.ps1")).toBe(false);
    expect(canPreview("design.fig")).toBe(false);
    expect(canPreview("noextension")).toBe(false);
  });
});
