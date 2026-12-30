import { describe, expect, it } from "vitest";

import { groupShortcutButtons, shortcutToken } from "./mouseKeyToken";

describe("groupShortcutButtons", () => {
  it("shows a Back button inside a combo as one button", () => {
    expect(groupShortcutButtons(["LeftMeta", "[", "MouseRight"])).toEqual([
      shortcutToken(["LeftMeta"], "["),
      "MouseRight",
    ]);
  });

  it("leaves other combos alone", () => {
    for (const tokens of [
      ["LeftShift", "LeftMeta", "["],
      ["LeftMeta", "A"],
      ["MouseRight", "MouseLeft"],
    ]) {
      expect(groupShortcutButtons(tokens)).toEqual(tokens);
    }
  });
});
