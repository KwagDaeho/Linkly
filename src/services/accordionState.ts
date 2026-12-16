import { ACCORDION_OPEN_KEY } from "@/constants/storage";

const readMap = (): Record<string, boolean> => {
  try {
    const raw = localStorage.getItem(ACCORDION_OPEN_KEY);
    if (raw === null) {
      return {};
    }
    const parsed: unknown = JSON.parse(raw);
    if (parsed === null || typeof parsed !== "object") {
      return {};
    }
    const map: Record<string, boolean> = {};
    for (const [key, value] of Object.entries(parsed)) {
      if (typeof value === "boolean") {
        map[key] = value;
      }
    }
    return map;
  } catch {
    return {};
  }
};

export const readAccordionOpen = (id: string, fallback: boolean): boolean => {
  const map = readMap();
  return id in map ? map[id]! : fallback;
};

export const writeAccordionOpen = (id: string, open: boolean): void => {
  try {
    const map = readMap();
    map[id] = open;
    localStorage.setItem(ACCORDION_OPEN_KEY, JSON.stringify(map));
  } catch {
    /* ignore quota / private mode */
  }
};

/** Stable ids for persisted accordion open state. */
export const accordionStateId = {
  mousePointerScroll: "mouse.pointerScroll",
  mouseBallScroll: "mouse.ballScroll",
  triggerButtonMapping: "trigger.buttonMapping",
  triggerComboMapping: "trigger.comboMapping",
  triggerGesture: "trigger.gesture",
  systemMultiKeyboard: "system.multiKeyboard",
} as const;

export const pointerDeviceAccordionId = (deviceKey: string): string =>
  `pointer.device.${deviceKey}`;
