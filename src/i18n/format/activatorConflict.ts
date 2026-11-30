import type { ActivatorConflict } from "@/domain/profile/triggerConflict";
import type { Lang } from "@/types";

import { t } from "../translate";
import { fillTemplate } from "./template";

/** "이미 제스쳐 홀딩키로 사용 중인 키입니다." */
export const formatActivatorConflict = (conflict: ActivatorConflict, lang: Lang): string => {
  const i18n = t(lang);
  const where =
    conflict.kind === "trigger"
      ? i18n.buttonMapping
      : conflict.kind === "combo"
        ? i18n.comboMapping
        : `${conflict.kind === "gesture" ? i18n.gestureShape : i18n.ballScrollShort} ${
            conflict.slot === "hold" ? i18n.ballScrollHold : i18n.ballScrollToggle
          }`;
  return fillTemplate(i18n.activatorInUse, { where });
};
