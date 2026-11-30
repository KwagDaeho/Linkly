import { comboEffectiveTrigger, activatorsEqual } from "@/domain/input/activator";
import {
  activatorToCaptureToken,
  activatorToCustomKeyToken,
} from "@/domain/keys/mouseKeyToken";
import { keyModifierTokensMatch } from "@/domain/keys/modifiers";
import { normalizeActivator } from "@/domain/profile/mouseButton";
import { ballScrollOf } from "@/domain/profile";
import { gestureSettingsOf } from "@/domain/profile/patches/gestures";
import type { Activator, BallScrollSlot, Profile } from "@/types";

import {
  scopedButtonMappingsOf,
  scopedCustomMappingsOf,
  type TriggerScope,
} from "./triggerScope";

export class DuplicateActivatorError extends Error {
  readonly code = "duplicate_activator" as const;

  constructor() {
    super("duplicate_activator");
    this.name = "DuplicateActivatorError";
  }
}

const conflictTokensFor = (activator: Activator): Set<string> => {
  const normalized = normalizeActivator(activator);
  const tokens = new Set<string>();
  for (const token of [
    activatorToCaptureToken(normalized),
    activatorToCustomKeyToken(normalized),
  ]) {
    if (token !== null) {
      tokens.add(token);
    }
  }
  return tokens;
};

/** Same physical control even when stored as device vs mouse, etc. */
export const activatorsConflict = (a: Activator, b: Activator): boolean => {
  if (activatorsEqual(a, b)) {
    return true;
  }
  const na = normalizeActivator(a);
  const nb = normalizeActivator(b);
  if (
    na.type === "key" &&
    nb.type === "key" &&
    keyModifierTokensMatch(na.name, nb.name)
  ) {
    return true;
  }
  const left = conflictTokensFor(a);
  for (const token of conflictTokensFor(b)) {
    if (left.has(token)) {
      return true;
    }
  }
  return false;
};

/** Another row in this scope already owns the same single trigger. */
export const findButtonMappingActivatorConflict = (
  profile: Profile,
  scope: TriggerScope,
  activator: Activator,
  exceptEntryId?: string,
): string | null => {
  for (const entry of scopedButtonMappingsOf(profile, scope)) {
    if (entry.id === exceptEntryId) {
      continue;
    }
    if (
      entry.activator !== null &&
      activatorsConflict(entry.activator, activator)
    ) {
      return entry.id;
    }
  }
  return null;
};

/** Hold / toggle key slots that arm a mode (ball scroll, gestures). */
export type ActivatorSlotOwner = "ballScroll" | "gesture";

/** Where a key is already in use (for the "already used" toast). */
export type ActivatorConflict =
  | { kind: "trigger" }
  | { kind: "combo" }
  | { kind: ActivatorSlotOwner; slot: BallScrollSlot };

export type ActivatorConflictExcept = {
  buttonMappingEntryId?: string;
  /** The hold/toggle slot being (re)assigned — it may keep its own key. */
  activatorSlot?: { owner: ActivatorSlotOwner; slot: BallScrollSlot };
};

/** Every hold/toggle key a mode currently uses. */
const activatorSlotKeys = (
  profile: Profile,
): { owner: ActivatorSlotOwner; slot: BallScrollSlot; activator: Activator | null | undefined }[] => {
  const ballScroll = ballScrollOf(profile.ballScroll);
  const gestures = gestureSettingsOf(profile);
  return [
    { owner: "ballScroll", slot: "toggle", activator: ballScroll.toggleActivator },
    { owner: "ballScroll", slot: "hold", activator: ballScroll.holdActivator },
    { owner: "gesture", slot: "toggle", activator: gestures.toggleActivator },
    { owner: "gesture", slot: "hold", activator: gestures.holdActivator },
  ];
};

/** What already owns `activator` in this scope, if anything. */
export const findActivatorConflict = (
  profile: Profile,
  scope: TriggerScope,
  activator: Activator,
  except?: ActivatorConflictExcept,
): ActivatorConflict | null => {
  if (
    findButtonMappingActivatorConflict(
      profile,
      scope,
      activator,
      except?.buttonMappingEntryId,
    ) !== null
  ) {
    return { kind: "trigger" };
  }
  // Device rows overlay common ones on purpose — only clash within the device.
  if (scope.kind === "device") {
    return null;
  }
  for (const entry of scopedCustomMappingsOf(profile, scope)) {
    const trigger = comboEffectiveTrigger(entry.activator);
    if (trigger !== null && activatorsConflict(trigger, activator)) {
      return { kind: "combo" };
    }
  }
  for (const key of activatorSlotKeys(profile)) {
    const own =
      except?.activatorSlot?.owner === key.owner && except.activatorSlot.slot === key.slot;
    if (!own && key.activator != null && activatorsConflict(key.activator, activator)) {
      return { kind: key.owner, slot: key.slot };
    }
  }
  return null;
};

export const findScopedActivatorConflict = (
  profile: Profile,
  scope: TriggerScope,
  activator: Activator,
  except?: ActivatorConflictExcept,
): boolean => findActivatorConflict(profile, scope, activator, except) !== null;

export const assertScopedActivatorAvailable = (
  profile: Profile,
  scope: TriggerScope,
  activator: Activator,
  except?: ActivatorConflictExcept,
): void => {
  if (findScopedActivatorConflict(profile, scope, activator, except)) {
    throw new DuplicateActivatorError();
  }
};
