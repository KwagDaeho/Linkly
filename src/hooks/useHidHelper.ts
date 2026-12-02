import { useCallback, useEffect, useState } from "react";

import * as tauri from "@/services/tauri";
import type { HidHelperStatus } from "@/types";

const POLL_MS = 1000;

/** One poller shared by every subscriber (status shells out to `systemextensionsctl`). */
type Snapshot = { status: HidHelperStatus | null; busy: boolean };
let snapshot: Snapshot = { status: null, busy: false };
const listeners = new Set<(next: Snapshot) => void>();
let timer: number | null = null;

const publish = (next: Partial<Snapshot>) => {
  snapshot = { ...snapshot, ...next };
  listeners.forEach((listener) => listener(snapshot));
};

const refresh = async () => {
  try {
    publish({ status: await tauri.hidHelperStatus() });
  } catch {
    // Keep the last status; the next poll retries.
  }
};

const subscribe = (listener: (next: Snapshot) => void) => {
  listeners.add(listener);
  if (timer === null) {
    void refresh();
    timer = window.setInterval(() => void refresh(), POLL_MS);
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && timer !== null) {
      window.clearInterval(timer);
      timer = null;
    }
  };
};

/** Resolves to an error message, or null on success. */
const run = async (action: () => Promise<HidHelperStatus>): Promise<string | null> => {
  publish({ busy: true });
  try {
    publish({ status: await action() });
    return null;
  } catch (error) {
    return String(error);
  } finally {
    publish({ busy: false });
  }
};

/** Live status of the HID helper + driver, with install / remove actions. */
export const useHidHelper = () => {
  const [state, setState] = useState<Snapshot>(snapshot);
  useEffect(() => subscribe(setState), []);
  const install = useCallback(() => run(tauri.hidHelperInstall), []);
  const uninstall = useCallback(() => run(tauri.hidHelperUninstall), []);
  return { status: state.status, busy: state.busy, install, uninstall };
};
