import type { Action, MouseClickButton } from "../action";
import type { GestureSettings } from "./gesture";

export type ButtonId =
  | "left"
  | "right"
  | "middle"
  | "back"
  | "forward"
  | "fn1"
  | "fn2"
  | "fn3"
  | "wheel_tilt_left"
  | "wheel_tilt_right";

export type ButtonBinding = {
  click: Action;
  longPress: Action;
  /** Hold → fire longPress once. Exclusive with autoClick. */
  longPressEnabled?: boolean;
  /** Hold → repeat click. Exclusive with longPressEnabled. */
  autoClick?: boolean;
};

export type Activator =
  | { type: "key"; name: string }
  | { type: "mouse"; button: MouseClickButton }
  | { type: "device"; button: ButtonId }
  /** A button with no normal event, learned from a device's raw HID report. */
  | { type: "raw_button"; device: string; report: number; bit: number; name?: string }
  /** A button that sends a whole keyboard shortcut at once (e.g. mouse Back = ⌘[). */
  | { type: "shortcut"; modifiers: string[]; name: string }
  /** One wheel notch, in the direction the page scrolls. */
  | { type: "scroll"; direction: "up" | "down" | "left" | "right" };

export type BallScrollSlot = "toggle" | "hold";

export type BallScrollSettings = {
  toggleEnabled: boolean;
  toggleActivator: Activator | null;
  holdEnabled: boolean;
  holdActivator: Activator | null;
  invertVertical?: boolean;
  invertHorizontal?: boolean;
  /** Dedicated ball→scroll multiplier. Default 1.0. */
  speed?: number;
};

export type ResolvedBallScrollSettings = {
  toggleEnabled: boolean;
  toggleActivator: Activator | null;
  holdEnabled: boolean;
  holdActivator: Activator | null;
  invertVertical: boolean;
  invertHorizontal: boolean;
  speed: number;
};

export type ComboActivator = {
  modifiers: string[];
  keys: string[];
  /** Legacy device-button trigger when `trigger` is absent. */
  button?: ButtonId;
  /** Any captured input (key, mouse N, trackball button, …). */
  trigger?: Activator;
};

export type CustomMappingEntry = {
  id: string;
  activator: ComboActivator;
} & ButtonBinding;

export type ButtonMappingEntry = {
  id: string;
  activator: Activator | null;
} & ButtonBinding;

export type Profile = {
  name: string;
  buttons: Partial<Record<ButtonId, Action | ButtonBinding>>;
  /** User-defined input → action rows (replaces fixed catalog UI). */
  buttonMappings?: ButtonMappingEntry[];
  pointer: {
    speed: number;
    speedX?: number;
    speedY?: number;
    acceleration: boolean;
    scrollSpeed: number;
    scrollSpeedVertical?: number;
    scrollSpeedHorizontal?: number;
    naturalScroll: boolean;
    invertVerticalScroll?: boolean;
    invertHorizontalScroll?: boolean;
  };
  ballScroll?: BallScrollSettings;
  /** Draw a shape while the hold/toggle activator is on → fire its action. */
  gestures?: GestureSettings;
  customMappings?: CustomMappingEntry[];
  enabled: boolean;
  /** Launch with window closed; stay in menu bar (like Cmd+W). */
  startMinimized?: boolean;
  /** No menu bar icon (the app keeps running). */
  hideMenuBarIcon?: boolean;
  /** Hold duration before long-press fires (ms). */
  longPressMs?: number;
  /** Per-device UI meta (key = `${vendorId}-${productId}`). */
  inputDeviceSettings?: Record<string, InputDeviceSettings>;
  /** Per-device trigger overrides when individual link is enabled. */
  deviceTriggerOverrides?: Record<string, DeviceTriggerOverride>;
};



export type InputDeviceSettings = {
  individualLinkEnabled?: boolean;
  displayName?: string;
  hidden?: boolean;
  /** Mouse / trackball / external trackpad turned on the desk: clockwise degrees. */
  rotation?: PointerRotation;
  /** Mirror the cursor's horizontal / vertical motion (after rotating). */
  flipX?: boolean;
  flipY?: boolean;
  /** Extra horizontal / vertical cursor multipliers on top of the speed (1–5×). */
  scaleX?: number;
  scaleY?: number;
  /** Extra horizontal / vertical scroll multipliers on top of the common speed (1–5×). */
  scrollScaleX?: number;
  scrollScaleY?: number;
  /** Scroll this device the opposite way of the common invert setting. */
  invertScrollX?: boolean;
  invertScrollY?: boolean;
};

export type PointerTransformPatch = Partial<
  Pick<
    InputDeviceSettings,
    | "rotation"
    | "flipX"
    | "flipY"
    | "scaleX"
    | "scaleY"
    | "scrollScaleX"
    | "scrollScaleY"
    | "invertScrollX"
    | "invertScrollY"
  >
>;

export type PointerRotation = 0 | 90 | 180 | 270;

export type DeviceTriggerOverride = {
  buttonMappings?: ButtonMappingEntry[];
  customMappings?: CustomMappingEntry[];
  longPressMs?: number;
};
