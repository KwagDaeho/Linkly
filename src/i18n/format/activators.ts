import type { Activator, ButtonId, Lang, MouseClickButton } from "@/types";
import {
  extraMouseButtonLabel,
  normalizeActivator,
  normalizeMouseButton,
} from "@/domain/profile/mouseButton";
import { shortcutToken } from "@/domain/keys/mouseKeyToken";
import { buttonLabel, t, entryLabel } from "../translate";
import { formatKeyChord } from "./keys";
/** Catalog entry ids for injectable mouse-click actions (SSOT with ACTION_CATALOG). */
const MOUSE_CLICK_ENTRY = {
  left: "mouse_left",
  right: "mouse_right",
  middle: "mouse_middle",
  back: "mouse_back",
  forward: "mouse_forward",
} as const satisfies Record<
  "left" | "right" | "middle" | "back" | "forward",
  string
>;
export const mouseClickLabel = (
  button: MouseClickButton | unknown,
  lang: Lang,
): string => {
  const normalized = normalizeMouseButton(button);
  if (typeof normalized === "object" && normalized.type === "other") {
    return extraMouseButtonLabel(normalized.number, lang);
  }
  if (typeof normalized === "string") {
    return entryLabel(MOUSE_CLICK_ENTRY[normalized], lang);
  }
  return lang === "ko" ? "마우스 버튼" : "Mouse button";
};
const deviceButtonLabel = (id: ButtonId, lang: Lang): string => {
  return buttonLabel(id, lang);
};
export const formatActivator = (activator: Activator, lang: Lang): string => {
  const normalized = normalizeActivator(activator);
  if (normalized.type === "key") {
    return formatKeyChord([normalized.name], lang);
  }
  if (normalized.type === "mouse") {
    return mouseClickLabel(normalized.button, lang);
  }
  if (normalized.type === "shortcut") {
    return formatKeyChord([shortcutToken(normalized.modifiers, normalized.name)], lang);
  }
  if (normalized.type === "scroll") {
    return formatKeyChord([`scroll_${normalized.direction}`], lang);
  }
  if (normalized.type === "raw_button") {
    const button = `${t(lang).rawButton} ${normalized.bit}`;
    return normalized.name ? `${normalized.name} · ${button}` : button;
  }
  return deviceButtonLabel(normalized.button, lang);
};
