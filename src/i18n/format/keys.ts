import type { Lang } from "@/types";
import { normalizeKeys } from "@/domain/keys";
import {
  formatGenericModifierIcon,
  formatSidedModifierIcon,
} from "@/domain/keys/modifierLabel";
import { COMMAND_BUTTON_KEYS, shortcutTokenKeys } from "@/domain/keys/mouseKeyToken";
import { mediaKeyLabel } from "@/domain/keys/mediaKeys";
import { mouseButtonNumberLabel } from "@/domain/profile/mouseButton";
import { buttonLabel } from "../translate";

/** Capture / pill labels — same SSOT as button mapping `buttons.*`. */
const CAPTURE_MOUSE_TO_BUTTON_ID: Record<string, string> = {
  MouseLeft: "left",
  MouseRight: "right",
  MouseMiddle: "middle",
  MouseBack: "back",
  MouseForward: "forward",
  Fn1: "fn1",
  Fn2: "fn2",
  Fn3: "fn3",
  WheelTiltLeft: "wheel_tilt_left",
  WheelTiltRight: "wheel_tilt_right",
};

const formatMouseKeyToken = (token: string, lang: Lang): string | null => {
  const buttonId = CAPTURE_MOUSE_TO_BUTTON_ID[token];
  if (buttonId !== undefined) {
    return buttonLabel(buttonId, lang);
  }
  if (token.startsWith("Button")) {
    return mouseButtonNumberLabel(token.slice("Button".length), lang);
  }
  return null;
};

/** Keypad keys without a name of their own (macOS keycodes). */
const KEYPAD_SYMBOLS: Record<string, string> = {
  keycode_65: ".",
  keycode_67: "*",
  keycode_69: "+",
  keycode_75: "/",
  keycode_76: "Enter",
  keycode_78: "−",
  keycode_81: "=",
  keycode_82: "0",
  keycode_83: "1",
  keycode_84: "2",
  keycode_85: "3",
  keycode_86: "4",
  keycode_87: "5",
  keycode_88: "6",
  keycode_89: "7",
  keycode_91: "8",
  keycode_92: "9",
};

/** What a ⌘ shortcut sent by a mouse button means: `[ko, en]`. */
const COMMAND_SHORTCUT_NAMES: Record<
  (typeof COMMAND_BUTTON_KEYS)[number],
  [string, string]
> = {
  "[": ["뒤로 가기", "Back"],
  "]": ["앞으로 가기", "Forward"],
  keycode_69: ["확대", "Zoom in"],
  keycode_78: ["축소", "Zoom out"],
};

const formatShortcutButton = (keys: string[], lang: Lang): string => {
  const name = keys[keys.length - 1]!;
  const known = (COMMAND_SHORTCUT_NAMES as Record<string, [string, string] | undefined>)[name];
  if (known !== undefined && keys.length === 2 && keys[0]!.endsWith("Meta")) {
    return `${known[lang === "ko" ? 0 : 1]} (⌘${KEYPAD_SYMBOLS[name] ?? name})`;
  }
  return keys.map((key) => formatKeyTokenLabel(key, lang)).join(" + ");
};

export const formatKeyTokenLabel = (token: string, lang: Lang): string => {
  const shortcut = shortcutTokenKeys(token);
  if (shortcut !== null) {
    return formatShortcutButton(shortcut, lang);
  }
  const keypad = KEYPAD_SYMBOLS[token];
  if (keypad !== undefined) {
    return lang === "ko" ? `숫자패드 ${keypad}` : `Keypad ${keypad}`;
  }
  const mouseLabel = formatMouseKeyToken(token, lang);
  if (mouseLabel !== null) {
    return mouseLabel;
  }
  const media = mediaKeyLabel(token, lang);
  if (media !== null) {
    return media;
  }
  const sided = formatSidedModifierIcon(token);
  if (sided !== null) {
    return sided;
  }
  const generic = formatGenericModifierIcon(token);
  if (generic !== null) {
    return generic;
  }
  switch (token) {
    case "Left":
      return "←";
    case "Right":
      return "→";
    case "Up":
      return "↑";
    case "Down":
      return "↓";
    case "Escape":
      return "Esc";
    case "Return":
      return "Enter/Return";
    case "scroll_up":
      return lang === "ko" ? "스크롤 위" : "Scroll up";
    case "scroll_down":
      return lang === "ko" ? "스크롤 아래" : "Scroll down";
    case "scroll_left":
      return lang === "ko" ? "스크롤 왼쪽" : "Scroll left";
    case "scroll_right":
      return lang === "ko" ? "스크롤 오른쪽" : "Scroll right";
    case "Space":
      return lang === "ko" ? "스페이스" : "Space";
    case "ForwardDelete":
      return "Delete ⌦";
    case "Delete":
      return "Backspace ⌫";
    case "PageUp":
      return "Page Up";
    case "PageDown":
      return "Page Down";
    default:
      if (/^f\d+$/i.test(token)) {
        return token.toUpperCase();
      }
      if (token.startsWith("keycode_")) {
        return lang === "ko" ? `키코드 ${token.slice(8)}` : `Key ${token.slice(8)}`;
      }
      return token;
  }
};

export const formatKeyChord = (keys: string[], lang: Lang): string => {
  const parts = normalizeKeys(keys).map((k) => formatKeyTokenLabel(k, lang));
  return parts.join("+");
};
