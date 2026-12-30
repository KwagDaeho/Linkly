import { useEffect, useRef } from "react";

import { armActivatorCaptureGrace, shouldDropActivatorCaptureEvent } from "@/domain/capture";
import { KEY_REMAP_CAPTURE_EVENT, setKeyRemapCapture } from "@/services/tauri";
import type { KeyRemapCapture } from "@/types";
import { ensurePointerHitTracking, hitCaptureCancelAtPointer } from "@/utils/pointerHit";

/**
 * While `session` is non-null, capture the next input on `deviceKey` (any
 * keyboard when null) and hand it to `onKey`. Capture is one-shot in Rust,
 * so every new `session` value re-arms it. Disarms on unmount / when `session` is null.
 */
export const useKeyRemapCapture = (
  session: string | null,
  deviceKey: string | null,
  onKey: (capture: KeyRemapCapture) => void,
  onCancel: () => void,
) => {
  const onCancelRef = useRef(onCancel);
  onCancelRef.current = onCancel;
  const onKeyRef = useRef(onKey);
  onKeyRef.current = onKey;

  useEffect(() => {
    if (session === null) {
      return;
    }
    let disposed = false;
    ensurePointerHitTracking();
    armActivatorCaptureGrace();
    const unlisten = import("@tauri-apps/api/event").then(async ({ listen }) => {
      const stops = await Promise.all([
        listen<KeyRemapCapture>(KEY_REMAP_CAPTURE_EVENT, (event) => {
          if (!disposed) {
            onKeyRef.current(event.payload);
          }
        }),
        // The device's left button: Cancel when it is over Cancel, else the answer.
        listen("capture-left-pointer", () => {
          if (disposed) {
            return;
          }
          if (hitCaptureCancelAtPointer()) {
            onCancelRef.current();
          } else if (!shouldDropActivatorCaptureEvent()) {
            onKeyRef.current({
              deviceKey: deviceKey ?? "",
              activator: { type: "mouse", button: "left" },
            });
          }
        }),
      ]);
      return () => stops.forEach((stop) => stop());
    });
    void unlisten.then(() => {
      if (!disposed) {
        void setKeyRemapCapture(true, deviceKey);
      }
    });
    return () => {
      disposed = true;
      void setKeyRemapCapture(false, null);
      void unlisten.then((stop) => stop());
    };
  }, [session, deviceKey]);
};
