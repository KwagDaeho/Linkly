import { CapturePromptModal } from "@/components/editors/shared";
import { usePrefs } from "@/hooks";
import { useKeyRemapCapture } from "@/hooks/useKeyRemapCapture";
import { fillTemplate } from "@/i18n";
import type { Activator } from "@/types";

interface DeviceTriggerCaptureProps {
  deviceKey: string;
  deviceLabel: string;
  onCaptured: (activator: Activator) => void;
  onCancel: () => void;
}

/** Captures the next key, button or wheel turn of one device (others are ignored). */
export const DeviceTriggerCapture = (props: DeviceTriggerCaptureProps) => {
  const { i18n } = usePrefs();
  useKeyRemapCapture(
    "device-trigger",
    props.deviceKey,
    (capture) => props.onCaptured(capture.activator),
    props.onCancel,
  );
  // Portal: the trigger pages slide with a CSS transform + overflow clip, which would
  // trap a fixed-position modal inside them (only the backdrop blur showed).
  // No Esc close: Esc may be the key being captured.
  return (
    <CapturePromptModal
      title={fillTemplate(i18n.deviceTriggerCaptureTitle, {
        device: props.deviceLabel,
      })}
      hint={i18n.deviceTriggerCaptureHint}
      status={i18n.deviceTriggerCaptureWaiting}
      cancelLabel={i18n.cancel}
      onCancel={props.onCancel}
      closeOnBackdrop
      portal
    />
  );
};
