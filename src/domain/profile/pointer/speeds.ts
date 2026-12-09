import type { Profile } from "@/types";

import { DEFAULT_LONG_PRESS_MS } from "@/constants/pointer";

export const POINTER_SPEED_MIN = 0.2;
export const POINTER_SPEED_MAX = 5;

/** Cursor speed for both axes (macOS scales them together; legacy speedX / speedY → the larger). */
export const pointerSpeed = (pointer: Profile["pointer"]): number => {
  const speed = Math.max(pointer.speedX ?? pointer.speed, pointer.speedY ?? pointer.speed);
  return Math.min(POINTER_SPEED_MAX, Math.max(POINTER_SPEED_MIN, speed));
};

export const scrollSpeedVertical = (pointer: Profile["pointer"]): number => {
  return pointer.scrollSpeedVertical !== undefined
    ? pointer.scrollSpeedVertical
    : pointer.scrollSpeed;
};

export const scrollSpeedHorizontal = (pointer: Profile["pointer"]): number => {
  return pointer.scrollSpeedHorizontal !== undefined
    ? pointer.scrollSpeedHorizontal
    : pointer.scrollSpeed;
};

export const invertVerticalScrollEnabled = (
  pointer: Profile["pointer"],
): boolean => {
  return pointer.invertVerticalScroll === true;
};

export const invertHorizontalScrollEnabled = (
  pointer: Profile["pointer"],
): boolean => {
  return pointer.invertHorizontalScroll === true;
};

export const longPressMs = (profile: Profile): number => {
  const raw =
    profile.longPressMs !== undefined
      ? profile.longPressMs
      : DEFAULT_LONG_PRESS_MS;
  return Math.min(2000, Math.max(150, raw));
};
