import type { MacroStep } from "../action";
import type { InstalledAppWithIcon } from "../device";
import type { ButtonId, ButtonMappingEntry, CustomMappingEntry } from "../profile";
export type PermissionKind = "accessibility" | "input_monitoring";

export type PermissionStatus = {
  accessibility: boolean;
  inputMonitoring: boolean;
  postEvent: boolean;
  ready: boolean;
};

/** Root HID helper + virtual keyboard driver (password-field keyboard merging). */
export type HidHelperStatus = {
  bundled: boolean;
  driverInstalled: boolean;
  driverActivated: boolean;
  helperInstalled: boolean;
  connected: boolean;
  accessGranted: boolean;
  keyboardReady: boolean;
  /** Device keys (`vid-pid`) the helper has seized / could not seize. */
  grabbed: string[];
  denied: string[];
  /** External keyboards connected now (merging needs two or more). */
  keyboardCount: number;
  /** Virtual mouse up (rotation works). */
  pointingReady: boolean;
  /** Rotated mice the helper has seized. */
  pointersGrabbed: string[];
  /** Mice whose rotation / flips / multipliers the helper has not applied yet. */
  pointersPending: string[];
};

export type ActionSlot = "click" | "long_press";

/** Chord-hold capture UX: start button → recognizing → 1s confirmed. */
export type HoldCapturePhase = "idle" | "recognizing" | "confirmed";

export type MappingTarget =
  | { kind: "button"; id: ButtonId }
  | { kind: "button_mapping"; id: string }
  | { kind: "custom"; id: string }
  | { kind: "gesture"; id: string };

export type EditorMode =
  | {
      kind: "custom_key";
      target: MappingTarget;
      slot: ActionSlot;
      listening: boolean;
      holdPhase: HoldCapturePhase;
      pending: string[];
      confirmed: string[];
    }
  | {
      kind: "macro";
      target: MappingTarget;
      slot: ActionSlot;
      steps: MacroStep[];
      keyPrompt: { mode: "add" } | { mode: "edit"; index: number } | null;
    }
  | {
      kind: "open_app";
      target: MappingTarget;
      slot: ActionSlot;
      query: string;
      selected: { name: string; bundleId: string } | null;
      apps: InstalledAppWithIcon[];
      loading: boolean;
      error: string | null;
    }
  | {
      kind: "ball_scroll_activator";
      slot: "toggle" | "hold";
      /** Same capture flow, assigning the gesture hold/toggle key instead. */
      target?: "gesture";
      rejected: string | null;
    }
  | {
      kind: "button_mapping_activator";
      entryId: string;
      /** Set while adding a row — profile gets the entry on capture commit. */
      draftEntry?: ButtonMappingEntry;
      rejected: string | null;
      listening: boolean;
    }
  | {
      kind: "custom_combo_activator";
      entryId: string;
      /** Set while adding a row — profile gets the entry on save. */
      draftEntry?: CustomMappingEntry;
      rejected: string | null;
      listening: boolean;
      holdPhase: HoldCapturePhase;
      pending: string[];
      confirmed: string[];
    };

export type TabId = "trigger" | "mouse" | "system";
export type Theme = "light" | "dark";
