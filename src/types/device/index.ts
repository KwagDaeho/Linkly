import type { Activator } from "../profile/model";
import type { ButtonId } from "../profile";

export type ButtonMeta = {
  id: ButtonId;
  hiddenFromMacos: boolean;
};

export type { InputEventLine, InputEventLink } from "./inputEvent";


export type KeyboardInfo = {
  deviceKey: string;
  vendorId: number;
  productId: number;
  productName: string;
};

/** Keyboard shown on a trigger sub-tab (device-info dialog). */
/** A connected mouse, trackball or external trackpad (Pointer tab rotation list). */
export type PointingDevice = {
  deviceKey: string;
  productName: string;
  vendorId: number;
  productId: number;
  /** Turned by Linkly itself (no HID helper). */
  trackpad: boolean;
};

export type DeviceInfoSummary = {
  deviceKey: string;
  productName: string;
  vendorId: number;
  productId: number;
  connected: boolean;
};

export type KeyRemapCapture = { deviceKey: string; activator: Activator };

export type InstalledApp = {
  name: string;
  bundleId: string;
  path: string;
};

export type InstalledAppWithIcon = InstalledApp & { icon?: string };
