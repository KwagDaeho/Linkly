import { describe, expect, it } from "vitest";

import type { InputEventLine } from "@/types";

import { formatViewerRow } from "./eventViewerRow";

const line = (patch: Partial<InputEventLine>): InputEventLine => ({
  tsMs: 0,
  source: "link",
  kind: "linkRemap",
  summary: "",
  detail: "",
  ...patch,
});

describe("formatViewerRow", () => {
  it("shows trigger → action", () => {
    const text = formatViewerRow(
      line({
        link: {
          trigger: { type: "device", button: "fn1" },
          gesture: false,
          action: { type: "double_click" },
          longPress: false,
        },
      }),
      "ko",
    );
    expect(text).toContain("→");
    expect(text.startsWith("→")).toBe(false);
  });

  it("names gestures and long presses", () => {
    const text = formatViewerRow(
      line({
        link: { trigger: null, gesture: true, action: { type: "double_click" }, longPress: true },
      }),
      "ko",
    );
    expect(text.startsWith("제스쳐 → ")).toBe(true);
    expect(text).toContain("길게 누름");
  });

  it("labels trackball button edges", () => {
    const text = formatViewerRow(
      line({ source: "hid", kind: "deviceButtonDown", summary: "device fn1 down" }),
      "en",
    );
    expect(text).not.toContain("device fn1");
  });
});
