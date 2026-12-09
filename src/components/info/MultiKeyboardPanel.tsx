import { Accordion, Button, Muted, Panel } from "@/components/ui";
import {
  multiKeyboardNeeded,
  setupReady,
  setupSteps,
  type SetupStepId,
} from "@/domain/input/multiKeyboardSetup";
import { useMultiKeyboardSetup } from "@/hooks/useMultiKeyboardSetup";
import { usePrefs } from "@/hooks/prefs";
import { accordionStateId } from "@/services/accordionState";
import { publishToast } from "@/services/toastBus";
import { cx } from "@/utils/cx";

import { MultiKeyboardSetupModal } from "./MultiKeyboardSetupModal";
import * as styles from "./PermissionPanel.css";
import * as panelStyles from "./MultiKeyboardPanel.css";

/** "HID helper" accordion (keyboard merging, mouse orientation); setup runs in a modal. */
export const MultiKeyboardPanel = () => {
  const { i18n } = usePrefs();
  const { status, busy, uninstall, setupOpen, startSetup, closeSetup } =
    useMultiKeyboardSetup();
  // Shown whatever the keyboard count: mouse orientation needs the helper too.
  if (status === null) {
    return null;
  }

  // Optional with one keyboard: say "not installed" rather than ask for setup.
  const needed = multiKeyboardNeeded(status);
  const accordion = (children: React.ReactNode, ready?: boolean) => (
    <Accordion
      label={i18n.secureMergeSection}
      status={
        ready === undefined
          ? undefined
          : ready
            ? i18n.secureMergeStatusReady
            : needed
              ? i18n.secureMergeStatusSetup
              : i18n.secureMergeStatusOptional
      }
      statusOn={ready === true}
      defaultOpen={ready === false && needed}
      stateKey={accordionStateId.systemMultiKeyboard}
    >
      <Panel variant="plain">{children}</Panel>
    </Accordion>
  );

  if (!status.bundled) {
    return accordion(
      <Muted className={panelStyles.note}>{i18n.secureMergeNotBundled}</Muted>,
    );
  }

  const installed = status.driverInstalled && status.helperInstalled;
  const ready = setupReady(status);
  const label: Record<SetupStepId, string> = {
    install: i18n.secureMergeStepInstall,
    approve: i18n.secureMergeStepDriverApprove,
    access: i18n.secureMergeStepAccess,
  };

  const onUninstall = async () => {
    const error = await uninstall();
    publishToast(error ?? i18n.secureMergeUninstalled);
  };

  return (
    <>
      {accordion(
        <>
          <Muted className={panelStyles.note}>
            {ready ? i18n.secureMergeReady : i18n.secureMergeHint}
          </Muted>
          {ready ? null : (
            <div className={panelStyles.setup}>
              <Button disabled={busy} onClick={() => void startSetup()}>
                {installed ? i18n.secureMergeContinue : i18n.secureMergeSetup}
              </Button>
            </div>
          )}
          <ul className={styles.permRows}>
            {setupSteps(status, false).map(({ id, phase }) => (
              <li key={id} className={styles.permRow}>
                <span className={styles.permName}>{label[id]}</span>
                <span
                  className={cx(
                    styles.permState,
                    phase === "done" && styles.permStateOn,
                  )}
                >
                  {phase === "done" ? i18n.permissionOn : i18n.permissionOff}
                </span>
                <span className={styles.permActions} />
              </li>
            ))}
          </ul>
          {status.helperInstalled ? (
            <div className={panelStyles.footer}>
              <Button
                size="tiny"
                variant="ghost"
                disabled={busy}
                onClick={() => void onUninstall()}
              >
                {i18n.secureMergeUninstall}
              </Button>
            </div>
          ) : null}
        </>,
        ready,
      )}
      {setupOpen ? (
        <MultiKeyboardSetupModal
          status={status}
          installing={busy}
          onClose={closeSetup}
        />
      ) : null}
    </>
  );
};
