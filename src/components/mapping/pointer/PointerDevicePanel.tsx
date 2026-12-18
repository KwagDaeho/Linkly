import { useState } from "react";

import { Button, Muted, Panel, Toggle } from "@/components/ui";
import {
  POINTER_AXIS_SCALE_MAX,
  POINTER_AXIS_SCALE_MIN,
  POINTER_ROTATIONS,
} from "@/constants/pointer";
import { setupReady } from "@/domain/input/multiKeyboardSetup";
import { deviceSettingsOf } from "@/domain/profile/triggerScope";
import { usePrefs, useProfileCtx } from "@/hooks";
import type { useMultiKeyboardSetup } from "@/hooks/useMultiKeyboardSetup";
import type {
  InputDeviceSettings,
  PointerTransformPatch,
  PointingDevice,
} from "@/types";

import { DeviceInfoModal } from "../button/DeviceInfoModal";
import * as panelStyles from "../mappingPanel.css";
import {
  Field,
  FieldGrid,
  FieldGroup,
  multiplier,
  ReleaseSlider,
} from "./PointerFields";
import * as styles from "./PointerScrollPanel.css";

const transformed = (settings: InputDeviceSettings): boolean =>
  (settings.rotation ?? 0) !== 0 ||
  settings.flipX === true ||
  settings.flipY === true ||
  (settings.scaleX ?? 1) > 1 ||
  (settings.scaleY ?? 1) > 1 ||
  (settings.scrollScaleX ?? 1) > 1 ||
  (settings.scrollScaleY ?? 1) > 1 ||
  settings.invertScrollX === true ||
  settings.invertScrollY === true;

/**
 * One connected device: orientation, extra pointer speed, extra scroll speed and
 * reversal. Mice and trackballs are replayed by the HID helper (scroll on top of Common);
 * trackpads are turned by Linkly itself (scroll on top of macOS).
 */
export const PointerDevicePanel = ({
  device,
  helper,
  onChanged,
}: {
  device: PointingDevice;
  helper: ReturnType<typeof useMultiKeyboardSetup>;
  /** A helper-driven setting changed (spinner until it is applied). */
  onChanged: (deviceKey: string) => void;
}) => {
  const { i18n } = usePrefs();
  const { profile, devices } = useProfileCtx();
  const [infoOpen, setInfoOpen] = useState(false);
  if (profile === null) {
    return null;
  }
  const helperMissing = helper.status !== null && !setupReady(helper.status);
  const settings = deviceSettingsOf(profile, device.deviceKey);
  const rotation = settings.rotation ?? 0;
  const set = (patch: PointerTransformPatch) => {
    devices.setPointerTransform(device.deviceKey, patch);
    if (!device.trackpad) {
      onChanged(device.deviceKey);
    }
  };
  type ScaleKey = "scaleX" | "scaleY" | "scrollScaleX" | "scrollScaleY";
  const scaleField = (label: string, key: ScaleKey) => (
    <Field label={label} nested>
      <ReleaseSlider
        label={label}
        min={POINTER_AXIS_SCALE_MIN}
        max={POINTER_AXIS_SCALE_MAX}
        step={0.05}
        value={settings[key] ?? 1}
        format={multiplier}
        onCommit={(value) => set({ [key]: value })}
      />
    </Field>
  );
  return (
    <Panel variant="plain">
      <div className={panelStyles.toolbar}>
        <Button
          variant="ghost"
          className={panelStyles.addButton}
          onClick={() => setInfoOpen(true)}
        >
          {i18n.deviceInfoButton}
        </Button>
      </div>
      {device.trackpad ? (
        <Muted as="p" className={styles.scopeNote}>
          {i18n.pointerTrackpadEdgeNote}
        </Muted>
      ) : null}
      <FieldGrid>
        <FieldGroup>{i18n.pointerOrientationTitle}</FieldGroup>
        <Field label={i18n.pointerRotation} nested>
          <span className={styles.rotationChoices} role="radiogroup">
            {POINTER_ROTATIONS.map((choice) => (
              <Button
                key={choice}
                size="tiny"
                variant={choice === rotation ? "default" : "ghost"}
                role="radio"
                aria-checked={choice === rotation}
                onClick={() => set({ rotation: choice })}
              >
                {`${choice}°`}
              </Button>
            ))}
          </span>
        </Field>
        <Field label={i18n.pointerFlipX} nested>
          <Toggle
            checked={settings.flipX === true}
            onChange={(flipX) => set({ flipX })}
          />
        </Field>
        <Field label={i18n.pointerFlipY} nested>
          <Toggle
            checked={settings.flipY === true}
            onChange={(flipY) => set({ flipY })}
          />
        </Field>
        <FieldGroup>{i18n.pointerScaleTitle}</FieldGroup>
        {scaleField(i18n.pointerScaleX, "scaleX")}
        {scaleField(i18n.pointerScaleY, "scaleY")}
        <FieldGroup>{i18n.scrollScaleTitle}</FieldGroup>
        {scaleField(i18n.pointerScaleX, "scrollScaleX")}
        {scaleField(i18n.pointerScaleY, "scrollScaleY")}
        <FieldGroup>
          {i18n.scrollInvertTitle}
          <Muted as="span" className={styles.groupHint}>
            {device.trackpad
              ? i18n.trackpadScrollInvertHint
              : i18n.deviceScrollInvertHint}
          </Muted>
        </FieldGroup>
        <Field label={i18n.pointerScaleX} nested>
          <Toggle
            checked={settings.invertScrollX === true}
            onChange={(invertScrollX) => set({ invertScrollX })}
          />
        </Field>
        <Field label={i18n.pointerScaleY} nested>
          <Toggle
            checked={settings.invertScrollY === true}
            onChange={(invertScrollY) => set({ invertScrollY })}
          />
        </Field>
      </FieldGrid>
      {!device.trackpad && helperMissing && transformed(settings) ? (
        <div className={styles.rotationSetup}>
          <Muted as="p" className={styles.scopeNote}>
            {helper.status?.bundled
              ? i18n.pointerRotationNeedsHelper
              : i18n.secureMergeNotBundled}
          </Muted>
          {helper.status?.bundled ? (
            <Button
              disabled={helper.busy}
              onClick={() => void helper.startSetup()}
            >
              {i18n.secureMergeSetup}
            </Button>
          ) : null}
        </div>
      ) : null}
      {infoOpen ? (
        <DeviceInfoModal
          device={{ ...device, connected: true }}
          onClose={() => setInfoOpen(false)}
        />
      ) : null}
    </Panel>
  );
};
