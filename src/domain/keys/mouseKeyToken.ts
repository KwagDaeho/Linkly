import type { Activator } from "@/types";

import { CHORD_MODIFIER_TOKENS } from "@/domain/keys/modifiers";
import {
  mouseButtonEventNumber,
  normalizeMouseButton,
} from "@/domain/profile/mouseButton";

const MOUSE_TOKEN: Record<string, string> = {
  left: "MouseLeft",
  right: "MouseRight",
  middle: "MouseMiddle",
  back: "MouseBack",
  forward: "MouseForward",
};

const CATALOG_BUTTON_TOKEN: Record<string, string> = {
  left: "MouseLeft",
  right: "MouseRight",
  middle: "MouseMiddle",
  back: "MouseBack",
  forward: "MouseForward",
  fn1: "Fn1",
  fn2: "Fn2",
  fn3: "Fn3",
  wheel_tilt_left: "WheelTiltLeft",
  wheel_tilt_right: "WheelTiltRight",
};

/** Token for chord-hold capture (keyboard + mouse + trackball). */
export const activatorToCaptureToken = (
  activator: Activator,
): string | null => {
  if (activator.type === "key") {
    return activator.name;
  }
  if (activator.type === "device") {
    return CATALOG_BUTTON_TOKEN[activator.button] ?? null;
  }
  return activatorToCustomKeyToken(activator);
};

const SHORTCUT_PREFIX = "shortcut:";

/** One pill for a button that sends a whole shortcut (it is one button, not a chord). */
export const shortcutToken = (modifiers: string[], name: string): string =>
  SHORTCUT_PREFIX + [...modifiers, name].join("|");

/** Keys of a `shortcutToken`, or null for any other token. */
export const shortcutTokenKeys = (token: string): string[] | null =>
  token.startsWith(SHORTCUT_PREFIX)
    ? token.slice(SHORTCUT_PREFIX.length).split("|")
    : null;

/** Keys whose ⌘ shortcut mouse buttons send: Back, Forward, zoom in, zoom out. */
export const COMMAND_BUTTON_KEYS = ["[", "]", "keycode_69", "keycode_78"] as const;

/** Combo pills: a button's ⌘ + key shows as that one button. */
export const groupShortcutButtons = (tokens: string[]): string[] => {
  const modifiers = tokens.filter((token) => CHORD_MODIFIER_TOKENS.has(token));
  const key = tokens.find((token) =>
    (COMMAND_BUTTON_KEYS as readonly string[]).includes(token),
  );
  if (key === undefined || modifiers.length !== 1 || modifiers[0] !== "LeftMeta") {
    return tokens;
  }
  return tokens.flatMap((token) =>
    token === "LeftMeta" ? [] : [token === key ? shortcutToken(["LeftMeta"], key) : token],
  );
};

/** Pill keys for a single-input trigger (null = unset / not displayable). */
export const activatorDisplayKeys = (activator: Activator | null): string[] | null => {
  if (activator === null) {
    return null;
  }
  if (activator.type === "shortcut") {
    return [shortcutToken(activator.modifiers, activator.name)];
  }
  if (activator.type === "scroll") {
    return [`scroll_${activator.direction}`];
  }
  const token = activatorToCaptureToken(activator);
  return token !== null ? [token] : null;
};

/** Serialize a captured mouse activator into a custom-key / keystroke token. */
export const activatorToCustomKeyToken = (
  activator: Activator,
): string | null => {
  if (activator.type === "device") {
    return CATALOG_BUTTON_TOKEN[activator.button] ?? null;
  }
  if (activator.type !== "mouse") {
    return null;
  }
  const normalized = normalizeMouseButton(activator.button);
  if (typeof normalized === "string") {
    return MOUSE_TOKEN[normalized] ?? null;
  }
  const cg = mouseButtonEventNumber(normalized);
  if (cg === null) {
    return null;
  }
  return `Button${cg + 1}`;
};
