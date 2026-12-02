import type { HidHelperStatus } from "@/types";

/** install = driver + helper in one administrator prompt; then the two approvals. */
export type SetupStepId = "install" | "approve" | "access";

/** done · running now · waiting on the user (System Settings) · not reached yet. */
export type SetupPhase = "done" | "working" | "needsYou" | "pending";

export type SetupStep = { id: SetupStepId; phase: SetupPhase };

/** Every step finished: the helper is merging keyboards. */
export const setupReady = (status: HidHelperStatus): boolean =>
  status.driverInstalled &&
  status.helperInstalled &&
  status.driverActivated &&
  status.accessGranted;

/**
 * Multiple-keyboard setup checklist. `installing` = the install command (download +
 * administrator prompt) is running; the approvals after it are the user's to give.
 */
export const setupSteps = (
  status: HidHelperStatus,
  installing: boolean,
): SetupStep[] => {
  const installed = status.driverInstalled && status.helperInstalled;
  const done: Record<SetupStepId, boolean> = {
    install: installed,
    approve: status.driverActivated,
    access: status.accessGranted,
  };
  const order: SetupStepId[] = ["install", "approve", "access"];
  const firstOpen = order.find((id) => !done[id]);
  return order.map((id) => {
    if (done[id]) {
      return { id, phase: "done" };
    }
    if (id === "install") {
      return { id, phase: installing ? "working" : "pending" };
    }
    return {
      id,
      phase: installed && id === firstOpen ? "needsYou" : "pending",
    };
  });
};

/** Merging (and so the helper) only matters with two or more external keyboards. */
export const multiKeyboardNeeded = (status: HidHelperStatus): boolean =>
  status.bundled && status.keyboardCount >= 2;

/** The settings section shows only while it matters (two or more keyboards). */
export const multiKeyboardPanelVisible = (status: HidHelperStatus): boolean =>
  multiKeyboardNeeded(status);

/**
 * Offer setup on its own: needed, and install / driver approval not done. The
 * Input Monitoring step is left out — its status arrives only once the helper
 * connects, which would flash the prompt on every launch.
 */
export const multiKeyboardPromptNeeded = (status: HidHelperStatus): boolean =>
  multiKeyboardNeeded(status) &&
  !(status.driverInstalled && status.helperInstalled && status.driverActivated);
