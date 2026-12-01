import { useEffect } from "react";

import { setRawButtonLearn } from "@/services/tauri";

/**
 * While a trigger capture is open, also listen for buttons that send no normal
 * event (raw HID only): whichever arrives first is captured.
 */
export const useRawButtonCapture = () => {
  useEffect(() => {
    void setRawButtonLearn(true).catch(() => undefined);
    return () => {
      void setRawButtonLearn(false).catch(() => undefined);
    };
  }, []);
};
