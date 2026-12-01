import { describe, expect, it } from "vitest";

import { refreshFolderFor } from "./folder-keys";

describe("refreshFolderFor", () => {
  it("passes a real folder through", () => {
    expect(refreshFolderFor("inbox")).toBe("inbox");
    expect(refreshFolderFor("Spam")).toBe("spam");
    expect(refreshFolderFor("sent")).toBe("sent");
  });

  it("pages Spam while Blocked is open", () => {
    // Blocked mail lives in Spam at the provider; Inbox would be the wrong page.
    expect(refreshFolderFor("blocked")).toBe("spam");
    expect(refreshFolderFor("Blocked")).toBe("spam");
  });

  it("refreshes Inbox for a label view", () => {
    expect(refreshFolderFor("label:Label_12")).toBe("inbox");
    expect(refreshFolderFor("label:important")).toBe("inbox");
  });
});
