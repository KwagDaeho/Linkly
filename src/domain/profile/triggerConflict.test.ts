import { describe, expect, it } from "vitest";

import {
  activatorsConflict,
  findButtonMappingActivatorConflict,
} from "@/domain/profile/triggerConflict";
import type { Profile } from "@/types";

const baseProfile = (): Profile =>
  ({
    enabled: true,
    buttonMappings: [
      {
        id: "a",
        activator: { type: "device", button: "fn1" },
        click: { type: "default" },
        longPress: { type: "disabled" },
        longPressEnabled: false,
        autoClick: false,
      },
      {
        id: "b",
        activator: null,
        click: { type: "default" },
        longPress: { type: "disabled" },
        longPressEnabled: false,
        autoClick: false,
      },
    ],
  }) as Profile;

describe("findButtonMappingActivatorConflict", () => {
  it("detects the same trigger on another row", () => {
    const profile = baseProfile();
    expect(
      findButtonMappingActivatorConflict(
        profile,
        { kind: "common" },
        { type: "device", button: "fn1" },
        "b",
      ),
    ).toBe("a");
  });

  it("ignores the row being edited", () => {
    const profile = baseProfile();
    expect(
      findButtonMappingActivatorConflict(
        profile,
        { kind: "common" },
        { type: "device", button: "fn1" },
        "a",
      ),
    ).toBeNull();
  });

  it("treats catalog left and mouse left as the same trigger", () => {
    const profile = baseProfile();
    profile.buttonMappings![0].activator = { type: "device", button: "left" };
    expect(
      findButtonMappingActivatorConflict(
        profile,
        { kind: "common" },
        { type: "mouse", button: "left" },
        "b",
      ),
    ).toBe("a");
    expect(
      activatorsConflict(
        { type: "device", button: "left" },
        { type: "mouse", button: "left" },
      ),
    ).toBe(true);
  });
});

describe("hold / toggle keys", () => {
  const button = (number: number) =>
    ({ type: "mouse", button: { type: "other", number } }) as const;
  const profile = {
    enabled: true,
    buttonMappings: [],
    ballScroll: { holdActivator: button(25) },
    gestures: { holdActivator: button(26), entries: [] },
  } as unknown as Profile;
  const COMMON = { kind: "common" } as const;

  it("rejects a key another mode already holds", async () => {
    const { findActivatorConflict } = await import("@/domain/profile/triggerConflict");
    expect(
      findActivatorConflict(profile, COMMON, button(25), {
        activatorSlot: { owner: "gesture", slot: "hold" },
      }),
    ).toEqual({ kind: "ballScroll", slot: "hold" });
    expect(
      findActivatorConflict(profile, COMMON, button(26), {
        activatorSlot: { owner: "ballScroll", slot: "toggle" },
      }),
    ).toEqual({ kind: "gesture", slot: "hold" });
  });

  it("lets a slot keep its own key and accepts free keys", async () => {
    const { findActivatorConflict } = await import("@/domain/profile/triggerConflict");
    expect(
      findActivatorConflict(profile, COMMON, button(26), {
        activatorSlot: { owner: "gesture", slot: "hold" },
      }),
    ).toBeNull();
    expect(findActivatorConflict(profile, COMMON, button(30))).toBeNull();
  });

  it("names where the key is used", async () => {
    const { formatActivatorConflict } = await import("@/i18n");
    expect(formatActivatorConflict({ kind: "gesture", slot: "hold" }, "ko")).toContain(
      "제스쳐 홀딩키로",
    );
  });
});
