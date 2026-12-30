import { groupShortcutButtons } from "@/domain/keys/mouseKeyToken";
import { buildComboErrorMessage } from "@/i18n";
import {
  beginHoldCaptureListening,
  captureWaitingPressButton,
  snapshotToComboActivator,
  stopHoldListening,
} from "@/domain/capture";
import { usePrefs } from "@/hooks/prefs";
import { useScopedTriggerApi } from "@/hooks/trigger/TriggerScopeContext";
import { useEditor } from "@/hooks/editor";
import type { ComboEditorState } from "@/types";

import { ChordHoldCaptureModal } from "../shared/ChordHoldCaptureModal";
import { HoldCapturePreviewView } from "../shared/HoldCapturePreview";

interface ComboActivatorEditorProps {
  editor: ComboEditorState;
}

export const ComboActivatorEditor = (props: ComboActivatorEditorProps) => {
  const { lang, i18n } = usePrefs();
  const { customMappings } = useScopedTriggerApi();
  const { setEditor } = useEditor();
  const editor = props.editor;
  const startLabel = i18n.captureStartTrigger;
  const canSave =
    editor.holdPhase === "confirmed" &&
    snapshotToComboActivator(editor.confirmed) !== null;
  const error = buildComboErrorMessage(editor.rejected, {
    incomplete: i18n.customMappingTriggerIncomplete,
    tilt: i18n.activatorRejectedTilt,
  });

  return (
    <ChordHoldCaptureModal
      title={i18n.customMappingTriggerTitle}
      hint={i18n.customMappingTriggerCaptureHint}
      preview={
        <HoldCapturePreviewView
          lang={lang}
          labels={{
            listeningWaiting: i18n.captureInputWaiting,
            inProgressTag: i18n.captureInProgressTag,
            waitingStart: captureWaitingPressButton(startLabel, lang),
          }}
          state={{
            ...editor,
            pending: groupShortcutButtons(editor.pending),
            confirmed: groupShortcutButtons(editor.confirmed),
          }}
        />
      }
      error={error}
      cancelLabel={i18n.cancel}
      saveLabel={i18n.save}
      startInputLabel={startLabel}
      retryLabel={i18n.captureRetryInput}
      listening={editor.listening}
      canSave={canSave}
      onCancel={() => setEditor(null)}
      onStartInput={() =>
        setEditor({
          ...editor,
          ...beginHoldCaptureListening(),
          rejected: null,
        })
      }
      onRetry={() =>
        setEditor({
          ...editor,
          ...beginHoldCaptureListening(),
          rejected: null,
        })
      }
      onStopListening={() =>
        setEditor((previous) =>
          previous?.kind === "custom_combo_activator"
            ? stopHoldListening(previous)
            : previous,
        )
      }
      onSave={() => {
        const combo = snapshotToComboActivator(editor.confirmed);
        if (combo === null) {
          return;
        }
        if (editor.draftEntry !== undefined) {
          customMappings.add({ ...editor.draftEntry, activator: combo });
        } else {
          customMappings.updateActivator(editor.entryId, combo);
        }
        setEditor(null);
      }}
    />
  );
};
