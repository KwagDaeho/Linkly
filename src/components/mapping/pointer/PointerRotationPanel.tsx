import type { ReactNode } from "react";

import { MultiKeyboardSetupModal } from "@/components/info/MultiKeyboardSetupModal";
import { Button, Muted, Toggle } from "@/components/ui";
import {
  POINTER_AXIS_SCALE_MAX,
  POINTER_AXIS_SCALE_MIN,
  POINTER_ROTATIONS,
} from "@/constants/pointer";
import { setupReady } from "@/domain/input/multiKeyboardSetup";
import { deviceDisplayName, deviceSettingsOf } from "@/domain/profile/triggerScope";
import { usePrefs, useProfileCtx } from "@/hooks";
import { useCommitOnRelease } from "@/hooks/useCommitOnRelease";
import { useMultiKeyboardSetup } from "@/hooks/useMultiKeyboardSetup";
import { usePointerApplyState } from "@/hooks/usePointerApplyState";
import { usePointingDevices } from "@/hooks/usePointingDevices";
import type { InputDeviceSettings, PointerTransformPatch } from "@/types";

import * as styles from "./PointerScrollPanel.css";

const transformed = (settings: InputDeviceSettings): boolean =>
  (settings.rotation ?? 0) !== 0 ||
  settings.flipX === true ||
  settings.flipY === true ||
  (settings.scaleX ?? 1) > 1 ||
  (settings.scaleY ?? 1) > 1;

const Field = ({
  label,
  nested,
  children,
}: {
  label: string;
  /** Sits under a group heading (indented). */
  nested?: boolean;
  children: ReactNode;
}) => (
  <>
    <span className={nested ? styles.deviceLabelNested : styles.deviceLabel}>{label}</span>
    <span className={styles.deviceControl}>{children}</span>
  </>
);

/** Axis multiplier: follows the drag, applied on release. */
const ScaleSlider = (props: {
  label: string;
  value: number;
  onCommit: (value: number) => void;
}) => {
  const slider = useCommitOnRelease(props.value, props.onCommit);
  return (
    <>
      <input
        className={styles.scaleRange}
        type="range"
        aria-label={props.label}
        min={POINTER_AXIS_SCALE_MIN}
        max={POINTER_AXIS_SCALE_MAX}
        step={0.05}
        value={slider.value}
        {...slider.inputProps}
      />
      <span className={styles.scaleValue}>{`${slider.value.toFixed(2)}×`}</span>
    </>
  );
};

/** Per-device rotation / mirroring / axis multipliers, replayed by the HID helper. */
export const PointerRotationPanel = () => {
  const { i18n } = usePrefs();
  const { profile, devices } = useProfileCtx();
  const connected = usePointingDevices();
  const helper = useMultiKeyboardSetup();
  const apply = usePointerApplyState(helper.status?.connected === true);
  if (profile === null) {
    return null;
  }
  const anyTransformed = connected.some((device) =>
    transformed(deviceSettingsOf(profile, device.deviceKey)),
  );
  const helperReady = helper.status !== null && setupReady(helper.status);

  return (
    <>
      <h3 className={styles.sectionTitle}>{i18n.pointerRotationTitle}</h3>
      {connected.length === 0 ? (
        <Muted as="p" className={styles.scopeNote}>
          {i18n.pointerRotationNone}
        </Muted>
      ) : (
        <div className={styles.deviceList}>
          {connected.map((device) => {
            const settings = deviceSettingsOf(profile, device.deviceKey);
            const rotation = settings.rotation ?? 0;
            const set = (patch: PointerTransformPatch) => {
              devices.setPointerTransform(device.deviceKey, patch);
              apply.markChanged(device.deviceKey);
            };
            const scaleField = (label: string, key: "scaleX" | "scaleY") => (
              <Field label={label} nested>
                <ScaleSlider
                  label={label}
                  value={settings[key] ?? 1}
                  onCommit={(value) => set({ [key]: value })}
                />
              </Field>
            );
            return (
              <section key={device.deviceKey} className={styles.deviceCard}>
                <h4 className={styles.deviceName}>
                  <span className={styles.deviceNameText}>
                    {deviceDisplayName(profile, device.deviceKey, device.productName)}
                  </span>
                  {apply.applying(device.deviceKey) ? (
                    <span className={styles.applying} role="status">
                      <span className={styles.spinner} aria-hidden />
                      {i18n.pointerApplying}
                    </span>
                  ) : null}
                </h4>
                <div className={styles.deviceGrid}>
                  <Field label={i18n.pointerRotation}>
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
                  <Field label={i18n.pointerFlipX}>
                    <Toggle checked={settings.flipX === true} onChange={(flipX) => set({ flipX })} />
                  </Field>
                  <Field label={i18n.pointerFlipY}>
                    <Toggle checked={settings.flipY === true} onChange={(flipY) => set({ flipY })} />
                  </Field>
                  <span className={styles.deviceGroup}>{i18n.pointerScaleTitle}</span>
                  {scaleField(i18n.pointerScaleX, "scaleX")}
                  {scaleField(i18n.pointerScaleY, "scaleY")}
                </div>
              </section>
            );
          })}
        </div>
      )}
      {anyTransformed && !helperReady && helper.status !== null ? (
        <div className={styles.rotationSetup}>
          <Muted as="p" className={styles.scopeNote}>
            {helper.status.bundled ? i18n.pointerRotationNeedsHelper : i18n.secureMergeNotBundled}
          </Muted>
          {helper.status.bundled ? (
            <Button disabled={helper.busy} onClick={() => void helper.startSetup()}>
              {i18n.secureMergeSetup}
            </Button>
          ) : null}
        </div>
      ) : null}
      {helper.setupOpen && helper.status !== null ? (
        <MultiKeyboardSetupModal
          status={helper.status}
          installing={helper.busy}
          onClose={helper.closeSetup}
        />
      ) : null}
    </>
  );
};
