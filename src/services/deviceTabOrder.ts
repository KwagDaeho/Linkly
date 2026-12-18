import { DEVICE_TAB_ORDER_KEY } from "@/constants/storage";

/** Saved device tab order under `key` (trigger tabs by default). */
export const readDeviceTabOrder = (key: string = DEVICE_TAB_ORDER_KEY): string[] => {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === "string") : [];
  } catch {
    return [];
  }
};

export const writeDeviceTabOrder = (ids: string[], key: string = DEVICE_TAB_ORDER_KEY): void => {
  try {
    localStorage.setItem(key, JSON.stringify(ids));
  } catch {
    // Order just won't persist.
  }
};
