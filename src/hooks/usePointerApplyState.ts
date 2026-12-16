import { useCallback, useEffect, useState } from "react";

import { hidHelperStatus } from "@/services/tauri";

const POLL_MS = 120;
/** Show the spinner at least this long, so a fast apply still reads as "done". */
const MIN_MS = 300;
/** Give up waiting (helper missing, device unplugged…). */
const MAX_MS = 5000;

/**
 * Per-device "applying" state for Pointer tab transforms: on a change, poll the helper
 * quickly until it reports the device's new transform in effect.
 */
export const usePointerApplyState = (helperConnected: boolean) => {
  const [changedAt, setChangedAt] = useState<Record<string, number>>({});
  const [pending, setPending] = useState<string[]>([]);
  const waiting = Object.keys(changedAt).length > 0;

  useEffect(() => {
    if (!waiting) {
      return;
    }
    let alive = true;
    const tick = () =>
      void hidHelperStatus()
        .then((status) => {
          if (!alive) {
            return;
          }
          const now = Date.now();
          setPending(status.pointersPending);
          setChangedAt((prev) => {
            const next = Object.fromEntries(
              Object.entries(prev).filter(
                ([key, at]) =>
                  now - at < MAX_MS &&
                  (now - at < MIN_MS || status.pointersPending.includes(key)),
              ),
            );
            return Object.keys(next).length === Object.keys(prev).length ? prev : next;
          });
        })
        .catch(() => {});
    const id = window.setInterval(tick, POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [waiting]);

  const markChanged = useCallback(
    (deviceKey: string) => {
      if (helperConnected) {
        setChangedAt((prev) => ({ ...prev, [deviceKey]: Date.now() }));
      }
    },
    [helperConnected],
  );

  const applying = (deviceKey: string) =>
    deviceKey in changedAt && (pending.includes(deviceKey) || Date.now() - changedAt[deviceKey] < MIN_MS);

  return { markChanged, applying };
};
