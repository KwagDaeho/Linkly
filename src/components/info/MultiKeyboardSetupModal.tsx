import { Button, Modal, ModalFooter } from "@/components/ui";
import {
  setupReady,
  setupSteps,
  type SetupPhase,
  type SetupStepId,
} from "@/domain/input/multiKeyboardSetup";
import { usePrefs } from "@/hooks/prefs";
import * as tauri from "@/services/tauri";
import type { HidHelperStatus } from "@/types";
import { cx } from "@/utils/cx";

import * as styles from "./PermissionPanel.css";
import * as modalStyles from "./MultiKeyboardPanel.css";

interface MultiKeyboardSetupModalProps {
  status: HidHelperStatus;
  installing: boolean;
  onClose: () => void;
}

/** Stays up while setup runs: install, then the two approvals in System Settings. */
export const MultiKeyboardSetupModal = ({
  status,
  installing,
  onClose,
}: MultiKeyboardSetupModalProps) => {
  const { i18n } = usePrefs();
  const ready = setupReady(status);

  const label: Record<SetupStepId, string> = {
    install: i18n.secureMergeStepInstall,
    approve: i18n.secureMergeStepDriverApprove,
    access: i18n.secureMergeStepAccess,
  };
  const hint: Partial<Record<SetupStepId, string>> = {
    approve: i18n.secureMergeStepDriverApproveHint,
    access: i18n.secureMergeStepAccessHint,
  };
  const openSettings: Partial<Record<SetupStepId, () => void>> = {
    approve: () => void tauri.openDriverExtensionSettings(),
    access: () => void tauri.openInputMonitoringSettings(),
  };
  // needsYou: the "Open Settings" button says it; no state text beside it.
  const phaseLabel: Record<SetupPhase, string> = {
    done: i18n.secureMergeStepDone,
    working: i18n.secureMergeStepWorking,
    needsYou: "",
    pending: i18n.secureMergeStepPending,
  };

  const lead = installing
    ? i18n.secureMergeModalWorking
    : ready
      ? i18n.secureMergeModalDone
      : i18n.secureMergeModalWaiting;

  return (
    <Modal
      portal
      wide
      title={i18n.secureMergeModalTitle}
      hint={lead}
      onEscape={installing ? undefined : onClose}
    >
      <ul className={cx(styles.permRows, modalStyles.modalSteps)}>
        {setupSteps(status, installing).map(({ id, phase }) => (
          <li key={id} className={styles.permRow}>
            <span className={styles.permName}>
              {label[id]}
              {phase === "needsYou" && hint[id] !== undefined ? (
                <span className={styles.permHint}>{hint[id]}</span>
              ) : null}
            </span>
            <span
              className={cx(
                styles.permState,
                phase === "done" && styles.permStateOn,
              )}
            >
              {phaseLabel[phase]}
            </span>
            <span className={styles.permActions}>
              {phase === "needsYou" && openSettings[id] !== undefined ? (
                <Button size="tiny" onClick={openSettings[id]}>
                  {i18n.secureMergeOpenSettings}
                </Button>
              ) : null}
            </span>
          </li>
        ))}
      </ul>
      <ModalFooter>
        {ready ? (
          <Button onClick={onClose}>{i18n.secureMergeFinish}</Button>
        ) : (
          <Button variant="ghost" disabled={installing} onClick={onClose}>
            {i18n.secureMergeClose}
          </Button>
        )}
      </ModalFooter>
    </Modal>
  );
};
