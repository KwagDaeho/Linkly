import { createContext, useContext, useState } from "react";
import { ACTIVATOR_REJECT_DUPLICATE } from "@/domain/editors/activatorCapture";
import {
  DuplicateActivatorError,
  findActivatorConflict,
  type ActivatorConflict,
} from "@/domain/profile/triggerConflict";
import { useKeyCapture } from "@/hooks/capture/useKeyCapture";
import { usePrefs } from "@/hooks/prefs";
import { useProfileCtx } from "@/hooks/profile";
import { useTriggerScope } from "@/hooks/trigger/TriggerScopeContext";
import { useTriggerScopeMutations } from "@/hooks/trigger/useTriggerScopeMutations";
import { normalizeActivator } from "@/domain/profile/mouseButton";
import { applyCatalogSelection } from "@/services/catalogSelection";
import { publishToast } from "@/services/toastBus";
import { formatActivatorConflict } from "@/i18n";
import type {
  ActionSlot,
  ButtonId,
  ButtonMappingEntry,
  EditorContextValue,
  EditorMode,
} from "@/types";

export const EditorContext = createContext<EditorContextValue | null>(null);

export const useEditor = (): EditorContextValue => {
  const context = useContext(EditorContext);
  if (context === null) {
    throw new Error("useEditor must be used within EditorProvider");
  }
  return context;
};

export const useEditorState = (): EditorContextValue => {
  const { i18n, lang } = usePrefs();
  const {
    profile,
    ballScroll,
    gestures,
    mappings,
    catalogSelection: profileCatalog,
  } = useProfileCtx();
  const scope = useTriggerScope();
  const { buttonMappings, catalogSelection } =
    useTriggerScopeMutations(scope);
  const [editor, setEditor] = useState<EditorMode | null>(null);

  const rejectDuplicateActivator = (conflict?: ActivatorConflict | null) => {
    publishToast(
      conflict != null
        ? formatActivatorConflict(conflict, lang)
        : i18n.buttonMappingAlreadyRegistered,
    );
    setEditor((previous) => {
      if (
        previous?.kind !== "button_mapping_activator" &&
        previous?.kind !== "ball_scroll_activator"
      ) {
        return previous;
      }
      return { ...previous, rejected: ACTIVATOR_REJECT_DUPLICATE };
    });
  };

  useKeyCapture(
    editor,
    setEditor,
    profile,
    async (slot, activator) => {
      if (profile === null) {
        return false;
      }
      const next = normalizeActivator(activator);
      const owner = editor?.kind === "ball_scroll_activator" && editor.target === "gesture"
        ? "gesture"
        : "ballScroll";
      // A hold/toggle key must not already arm another mode or fire a trigger.
      const conflict = findActivatorConflict(profile, scope, next, {
        activatorSlot: { owner, slot },
      });
      if (conflict !== null) {
        rejectDuplicateActivator(conflict);
        return false;
      }
      if (owner === "gesture") {
        gestures.setActivator(slot, next);
        return true;
      }
      try {
        await ballScroll.assignActivator(slot, activator);
        return true;
      } catch (error) {
        if (error instanceof DuplicateActivatorError) {
          rejectDuplicateActivator();
        }
        return false;
      }
    },
    async (entryId, activator, draftEntry?: ButtonMappingEntry) => {
      if (profile === null) {
        return false;
      }
      const next = normalizeActivator(activator);
      const conflict = findActivatorConflict(profile, scope, next, {
        buttonMappingEntryId: entryId,
      });
      if (conflict !== null) {
        rejectDuplicateActivator(conflict);
        return false;
      }
      try {
        if (draftEntry !== undefined) {
          buttonMappings.add({ ...draftEntry, activator: next });
          return true;
        }
        await buttonMappings.updateActivator(entryId, next);
        return true;
      } catch (error) {
        if (error instanceof DuplicateActivatorError) {
          rejectDuplicateActivator();
        }
        return false;
      }
    },
  );
  const selectButton = (
    buttonId: ButtonId,
    slot: ActionSlot,
    value: string,
  ) => {
    profileCatalog.selectButton(buttonId, slot, value, setEditor);
  };
  const selectButtonMapping = (
    entryId: string,
    slot: ActionSlot,
    value: string,
  ) => {
    catalogSelection.selectButtonMapping(entryId, slot, value, setEditor);
  };
  return {
    editor,
    setEditor,
    catalogSelection: {
      selectButton,
      selectButtonMapping,
      selectCustom: (entryId, slot, value) =>
        catalogSelection.selectCustom(entryId, slot, value, setEditor),
      selectGesture: (entryId, value) =>
        applyCatalogSelection(
          { kind: "gesture", id: entryId },
          "click",
          value,
          profile,
          setEditor,
          mappings.updateSlot,
        ),
    },
  };
};
