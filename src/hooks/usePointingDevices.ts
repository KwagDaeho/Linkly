import { useEffect, useState } from "react";

import { listPointingDevices } from "@/services/tauri";
import type { PointingDevice } from "@/types";

const POLL_MS = 2000;

/** Connected mice, trackballs and external trackpads, polled while mounted (Pointer tab). */
export const usePointingDevices = (): PointingDevice[] => {
  const [devices, setDevices] = useState<PointingDevice[]>([]);
  useEffect(() => {
    let alive = true;
    const load = () =>
      void listPointingDevices()
        .then((next) => {
          if (alive) {
            setDevices((prev) => (JSON.stringify(prev) === JSON.stringify(next) ? prev : next));
          }
        })
        .catch(() => {});
    load();
    const id = window.setInterval(load, POLL_MS);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, []);
  return devices;
};
