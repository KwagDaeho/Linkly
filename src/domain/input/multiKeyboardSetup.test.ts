import { describe, expect, it } from "vitest";

import type { HidHelperStatus } from "@/types";

import {
  multiKeyboardPanelVisible,
  multiKeyboardPromptNeeded,
  setupReady,
  setupSteps,
} from "./multiKeyboardSetup";

const base: HidHelperStatus = {
  bundled: true,
  driverInstalled: false,
  driverActivated: false,
  helperInstalled: false,
  connected: false,
  accessGranted: false,
  keyboardReady: false,
  grabbed: [],
  denied: [],
  keyboardCount: 2,
};

const phases = (status: HidHelperStatus, installing = false) =>
  Object.fromEntries(setupSteps(status, installing).map((s) => [s.id, s.phase]));

describe("multiKeyboardSetup", () => {
  it("shows install steps working while installing", () => {
    expect(phases(base, true)).toEqual({
      install: "working",
      approve: "pending",
      access: "pending",
    });
  });

  it("asks the user for the first missing approval only", () => {
    const installed = { ...base, driverInstalled: true, helperInstalled: true };
    expect(phases(installed)).toMatchObject({ approve: "needsYou", access: "pending" });
    expect(phases({ ...installed, driverActivated: true })).toMatchObject({
      approve: "done",
      access: "needsYou",
    });
  });

  it("is ready once approvals are in", () => {
    const approved = {
      ...base,
      driverInstalled: true,
      helperInstalled: true,
      driverActivated: true,
      accessGranted: true,
    };
    expect(setupReady(approved)).toBe(true);
    expect(Object.values(phases(approved))).toEqual(["done", "done", "done"]);
  });

  it("hides the section and prompt with a single keyboard", () => {
    const one = { ...base, keyboardCount: 1 };
    expect(multiKeyboardPanelVisible(one)).toBe(false);
    expect(multiKeyboardPromptNeeded(one)).toBe(false);
    expect(multiKeyboardPanelVisible({ ...one, helperInstalled: true })).toBe(false);
  });

  it("prompts with two keyboards until install and driver approval are done", () => {
    expect(multiKeyboardPromptNeeded(base)).toBe(true);
    const installed = { ...base, driverInstalled: true, helperInstalled: true };
    expect(multiKeyboardPromptNeeded(installed)).toBe(true);
    // Access arrives only after the helper connects: no prompt flash at launch.
    expect(multiKeyboardPromptNeeded({ ...installed, driverActivated: true })).toBe(false);
    expect(multiKeyboardPromptNeeded({ ...base, bundled: false })).toBe(false);
  });
});
