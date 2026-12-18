import { useState } from "react";

import { DEVICE_TAB_ORDER_KEY } from "@/constants/storage";
import { readDeviceTabOrder, writeDeviceTabOrder } from "@/services/deviceTabOrder";

/** Saved order of device tabs (this Mac only); trigger tabs unless `key` says otherwise. */
export const useDeviceTabOrder = (
  key: string = DEVICE_TAB_ORDER_KEY,
): [string[], (ids: string[]) => void] => {
  const [order, setOrder] = useState<string[]>(() => readDeviceTabOrder(key));
  const saveOrder = (ids: string[]) => {
    setOrder(ids);
    writeDeviceTabOrder(ids, key);
  };
  return [order, saveOrder];
};
