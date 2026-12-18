import { POINTER_REF_DPI, SCROLL_BASE_HORIZONTAL_PX, SCROLL_BASE_VERTICAL_PX } from "@/constants/pointer";
import {
  invertHorizontalScrollEnabled,
  invertVerticalScrollEnabled,
  pointerSpeed,
  POINTER_SPEED_MAX,
  POINTER_SPEED_MIN,
  scrollSpeedHorizontal,
  scrollSpeedVertical,
} from "@/domain/profile";
import { usePrefs, useProfileCtx } from "@/hooks";
import { Muted, Panel, Toggle } from "@/components/ui";

import { Field, FieldGrid, FieldGroup, LiveSlider, multiplier, ReleaseSlider } from "./PointerFields";
import * as styles from "./PointerScrollPanel.css";

/** Multiplier and what it comes to (DPI or pixels per notch). */
const withBase = (base: number) => (value: number) =>
  `${multiplier(value)} (${Math.round(base * value)})`;

/** Common tab: settings shared by every mouse and trackball. */
export const PointerScrollPanel = () => {
  const { i18n } = usePrefs();
  const { profile, pointer } = useProfileCtx();
  if (profile === null) {
    return null;
  }
  const settings = profile.pointer;
  return (
    <Panel variant="plain">
      <Muted as="p" className={styles.scopeNote}>
        {i18n.pointerScopeNote}
      </Muted>
      <FieldGrid>
        <Field label={i18n.speed}>
          <ReleaseSlider
            label={i18n.speed}
            min={POINTER_SPEED_MIN}
            max={POINTER_SPEED_MAX}
            step={0.05}
            value={pointerSpeed(settings)}
            format={withBase(POINTER_REF_DPI)}
            onCommit={(value) => pointer.update("speed", value)}
          />
        </Field>
        <FieldGroup>{i18n.scrollSpeedTitle}</FieldGroup>
        <Field label={i18n.pointerScaleX} nested>
          <LiveSlider
            label={i18n.scrollSpeedHorizontal}
            min={0.1}
            max={5}
            step={0.05}
            value={scrollSpeedHorizontal(settings)}
            format={withBase(SCROLL_BASE_HORIZONTAL_PX)}
            onChange={(value) => pointer.update("scrollSpeedHorizontal", value)}
          />
        </Field>
        <Field label={i18n.pointerScaleY} nested>
          <LiveSlider
            label={i18n.scrollSpeedVertical}
            min={0.1}
            max={5}
            step={0.05}
            value={scrollSpeedVertical(settings)}
            format={withBase(SCROLL_BASE_VERTICAL_PX)}
            onChange={(value) => pointer.update("scrollSpeedVertical", value)}
          />
        </Field>
        <FieldGroup>{i18n.scrollInvertTitle}</FieldGroup>
        <Field label={i18n.pointerScaleX} nested>
          <Toggle
            checked={invertHorizontalScrollEnabled(settings)}
            onChange={(value) => pointer.update("invertHorizontalScroll", value)}
          />
        </Field>
        <Field label={i18n.pointerScaleY} nested>
          <Toggle
            checked={invertVerticalScrollEnabled(settings)}
            onChange={(value) => pointer.update("invertVerticalScroll", value)}
          />
        </Field>
        <Field label={i18n.acceleration}>
          <Toggle
            checked={settings.acceleration}
            onChange={(value) => pointer.update("acceleration", value)}
          />
        </Field>
      </FieldGrid>
    </Panel>
  );
};
