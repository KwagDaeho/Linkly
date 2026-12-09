import { describe, expect, it } from "vitest";

import { pointerSpeed } from "@/domain/profile";
import { withPointerPatch } from "@/domain/profile/patches/settings";
import type { Profile } from "@/types";

const pointer = (partial: Partial<Profile["pointer"]>): Profile["pointer"] => ({
  speed: 1,
  acceleration: true,
  scrollSpeed: 1,
  naturalScroll: false,
  ...partial,
});

describe("pointerSpeed", () => {
  it("uses the larger legacy axis speed", () => {
    expect(pointerSpeed(pointer({ speedX: 1.4, speedY: 1.1 }))).toBe(1.4);
  });

  it("allows slower than 1x down to 0.2x", () => {
    expect(pointerSpeed(pointer({ speed: 0.5 }))).toBe(0.5);
    expect(pointerSpeed(pointer({ speed: 0.2 }))).toBe(0.2);
    expect(pointerSpeed(pointer({ speed: 0.1 }))).toBe(0.2);
  });

  it("falls back to the unified speed", () => {
    expect(pointerSpeed(pointer({ speed: 2 }))).toBe(2);
  });
});

describe("withPointerPatch speed", () => {
  it("drops legacy per-axis speeds", () => {
    const profile = { pointer: pointer({ speedX: 3, speedY: 2 }) } as Profile;
    const next = withPointerPatch(profile, "speed", 1.5).pointer;
    expect(next.speedX).toBeUndefined();
    expect(next.speedY).toBeUndefined();
    expect(pointerSpeed(next)).toBe(1.5);
  });
});
