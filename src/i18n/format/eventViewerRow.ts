import { formatEventRowText } from "@/domain/input/eventViewer";
import { formatViewerBracketPhase } from "@/domain/input/eventViewerFormat";
import { normalizeMouseButton } from "@/domain/profile/mouseButton";
import type { Action, InputEventLine, InputEventLink, Lang } from "@/types";

import { buttonLabel, t } from "../translate";
import { describeAction } from "./action";
import { formatActivator } from "./activators";

/** Backend serde shapes (`{ other: { number } }`) → the UI's action/activator types. */
const uiAction = (action: Action): Action =>
  action.type === "mouse_click"
    ? { ...action, button: normalizeMouseButton(action.button) }
    : action;

/** `[트리거 - 공통]` / `[트리거 - 키보드 L]` and `[Fn1] → [더블클릭]`, shown in two colors. */
export const formatLinkParts = (
  link: InputEventLink,
  lang: Lang,
): { scope: string; flow: string } => {
  const i18n = t(lang);
  const trigger = link.gesture || link.trigger === null
    ? i18n.gestureShape
    : formatActivator(link.trigger, lang);
  const action = describeAction(uiAction(link.action), lang);
  const suffix = link.longPress ? ` (${i18n.viewerLongPress})` : "";
  return {
    scope: `[${i18n.viewerTrigger} - ${link.scope ?? i18n.triggerScopeCommon}]`,
    flow: `[${trigger}] → [${action}]${suffix}`,
  };
};

export const formatLinkRow = (link: InputEventLink, lang: Lang): string => {
  const { scope, flow } = formatLinkParts(link, lang);
  return `${scope} ${flow}`;
};

/** One viewer row: trigger → action lines, trackball buttons, then the generic format. */
export const formatViewerRow = (line: InputEventLine, lang: Lang): string => {
  if (line.link !== undefined) {
    return formatLinkRow(line.link, lang);
  }
  const raw = line.summary.match(/^raw (\d+) (down|up)$/);
  if (raw !== null) {
    return formatViewerBracketPhase(`${t(lang).rawButton} ${raw[1]}`, raw[2] as "down" | "up");
  }
  const device = line.summary.match(/^device (\S+) (down|up)$/);
  if (device !== null) {
    return formatViewerBracketPhase(buttonLabel(device[1]!, lang), device[2] as "down" | "up");
  }
  return formatEventRowText(line, lang);
};
