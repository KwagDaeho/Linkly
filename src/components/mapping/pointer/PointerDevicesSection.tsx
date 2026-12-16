import type { ReactNode } from "react";

import { MultiKeyboardSetupModal } from "@/components/info/MultiKeyboardSetupModal";
import { Accordion, Button, Muted, Panel, Toggle } from "@/components/ui";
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
import { pointerDeviceAccordionId } from "@/services/accordionState";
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

/**
 * One accordion per connected device: rotation, flips and axis multipliers. Mice and
 * trackballs are replayed by the HID helper; trackpads are turned by Linkly itself.
 */
export const PointerDevicesSection = () => {
  const { i18n } = usePrefs();
  const { profile, devices } = useProfileCtx();
  const connected = usePointingDevices();
  const helper = useMultiKeyboardSetup();
  const apply = usePointerApplyState(helper.status?.connected === true);
  if (profile === null) {
    return null;
  }
  const helperMissing = helper.status !== null && !setupReady(helper.status);

  if (connected.length === 0) {
    return (
      <Muted as="p" className={styles.scopeNote}>
        {i18n.pointerDevicesNone}
      </Muted>
    );
  }

  return (
    <>
      {connected.map((device) => {
        const settings = deviceSettingsOf(profile, device.deviceKey);
        const rotation = settings.rotation ?? 0;
        const set = (patch: PointerTransformPatch) => {
          devices.setPointerTransform(device.deviceKey, patch);
          if (!device.trackpad) {
            apply.markChanged(device.deviceKey);
          }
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
          <Accordion
            key={device.deviceKey}
            label={deviceDisplayName(profile, device.deviceKey, device.productName)}
            status={
              apply.applying(device.deviceKey) ? (
                <span className={styles.applying} role="status">
                  <span className={styles.spinner} aria-hidden />
                  {i18n.pointerApplying}
                </span>
              ) : null
            }
            defaultOpen={false}
            stateKey={pointerDeviceAccordionId(device.deviceKey)}
          >
            <Panel variant="plain">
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
              {!device.trackpad && helperMissing && transformed(settings) ? (
                <div className={styles.rotationSetup}>
                  <Muted as="p" className={styles.scopeNote}>
                    {helper.status?.bundled
                      ? i18n.pointerRotationNeedsHelper
                      : i18n.secureMergeNotBundled}
                  </Muted>
                  {helper.status?.bundled ? (
                    <Button disabled={helper.busy} onClick={() => void helper.startSetup()}>
                      {i18n.secureMergeSetup}
                    </Button>
                  ) : null}
                </div>
              ) : null}
            </Panel>
          </Accordion>
        );
      })}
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
