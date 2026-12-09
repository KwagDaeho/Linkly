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
import { formatSpeedPair } from "@/utils/format";
import {
  Muted,
  Panel,
  RangeField,
  ReleaseRangeField,
  SettingsList,
  SettingsRow,
  Toggle,
} from "@/components/ui";

import { PointerRotationPanel } from "./PointerRotationPanel";
import * as styles from "./PointerScrollPanel.css";

export const PointerScrollPanel = () => {
  const { i18n } = usePrefs();
  const { profile, pointer } = useProfileCtx();
  if (profile === null) {
    return null;
  }
  const profilePointer = profile.pointer;
  return (
    <Panel variant="plain">
      <Muted as="p" className={styles.scopeNote}>
        {i18n.pointerScopeNote}
      </Muted>
      <SettingsList>
        <SettingsRow>
          <ReleaseRangeField
            label={i18n.speed}
            format={(value) => formatSpeedPair(value, POINTER_REF_DPI)}
            min={POINTER_SPEED_MIN}
            max={POINTER_SPEED_MAX}
            step={0.05}
            value={pointerSpeed(profilePointer)}
            onCommit={(value) => pointer.update("speed", value)}
          />
        </SettingsRow>
        <SettingsRow>
          <RangeField
            label={i18n.scrollSpeedVertical}
            display={formatSpeedPair(
              scrollSpeedVertical(profilePointer),
              SCROLL_BASE_VERTICAL_PX,
            )}
            min={0.1}
            max={5}
            step={0.05}
            value={scrollSpeedVertical(profilePointer)}
            onChange={(value) => pointer.update("scrollSpeedVertical", value)}
          />
        </SettingsRow>
        <SettingsRow>
          <RangeField
            label={i18n.scrollSpeedHorizontal}
            display={formatSpeedPair(
              scrollSpeedHorizontal(profilePointer),
              SCROLL_BASE_HORIZONTAL_PX,
            )}
            min={0.1}
            max={5}
            step={0.05}
            value={scrollSpeedHorizontal(profilePointer)}
            onChange={(value) => pointer.update("scrollSpeedHorizontal", value)}
          />
        </SettingsRow>
        <SettingsRow>
          <Toggle
            variant="labelFirst"
            checked={profilePointer.acceleration}
            onChange={(value) => pointer.update("acceleration", value)}
          >
            {i18n.acceleration}
          </Toggle>
        </SettingsRow>
        <SettingsRow>
          <Toggle
            variant="labelFirst"
            checked={invertVerticalScrollEnabled(profilePointer)}
            onChange={(value) => pointer.update("invertVerticalScroll", value)}
          >
            {i18n.invertVertical}
          </Toggle>
        </SettingsRow>
        <SettingsRow>
          <Toggle
            variant="labelFirst"
            checked={invertHorizontalScrollEnabled(profilePointer)}
            onChange={(value) =>
              pointer.update("invertHorizontalScroll", value)
            }
          >
            {i18n.invertHorizontal}
          </Toggle>
        </SettingsRow>
      </SettingsList>
      <PointerRotationPanel />
    </Panel>
  );
};
