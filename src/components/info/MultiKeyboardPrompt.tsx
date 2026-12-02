import { useState } from "react";

import { Button, Modal, ModalFooter } from "@/components/ui";
import { MULTI_KEYBOARD_PROMPT_DISMISSED_KEY } from "@/constants/storage";
import { multiKeyboardPromptNeeded } from "@/domain/input/multiKeyboardSetup";
import { useMultiKeyboardSetup } from "@/hooks/useMultiKeyboardSetup";
import { usePrefs } from "@/hooks/prefs";

import { MultiKeyboardSetupModal } from "./MultiKeyboardSetupModal";
import * as styles from "./MultiKeyboardPanel.css";

const loadDismissed = (): boolean => {
  try {
    return localStorage.getItem(MULTI_KEYBOARD_PROMPT_DISMISSED_KEY) === "1";
  } catch {
    return false;
  }
};

const saveDismissed = () => {
  try {
    localStorage.setItem(MULTI_KEYBOARD_PROMPT_DISMISSED_KEY, "1");
  } catch {
    // Not persisted: the prompt may come back next launch.
  }
};

/**
 * Two or more keyboards without the helper set up: offer setup once per launch.
 * "Ignore" stops it for good; the System tab section still sets it up.
 */
export const MultiKeyboardPrompt = () => {
  const { i18n } = usePrefs();
  const { status, busy, setupOpen, startSetup, closeSetup } = useMultiKeyboardSetup();
  const [dismissed, setDismissed] = useState(loadDismissed);
  const [answered, setAnswered] = useState(false);

  if (status === null) {
    return null;
  }
  if (setupOpen) {
    return <MultiKeyboardSetupModal status={status} installing={busy} onClose={closeSetup} />;
  }
  if (dismissed || answered || !multiKeyboardPromptNeeded(status)) {
    return null;
  }

  const ignore = () => {
    saveDismissed();
    setDismissed(true);
  };
  const setUp = () => {
    setAnswered(true);
    void startSetup();
  };

  return (
    <Modal portal wide title={i18n.secureMergePromptTitle} onEscape={() => setAnswered(true)}>
      <p className={styles.promptBody}>{i18n.secureMergePromptBody}</p>
      <ModalFooter>
        <Button variant="ghost" onClick={ignore}>
          {i18n.secureMergePromptIgnore}
        </Button>
        <Button onClick={setUp}>{i18n.secureMergePromptSetup}</Button>
      </ModalFooter>
    </Modal>
  );
};
