import { useState } from "react";

import { MultiKeyboardSetupModal } from "@/components/info/MultiKeyboardSetupModal";
import { SegmentTabs } from "@/components/layout/SegmentTabs";
import { SlidePages } from "@/components/layout/SlidePages";
import { Accordion, Modal } from "@/components/ui";
import { applySavedOrder } from "@/domain/list/dragReorder";
import { deviceDisplayName } from "@/domain/profile/triggerScope";
import { usePrefs, useProfileCtx } from "@/hooks";
import { useMultiKeyboardSetup } from "@/hooks/useMultiKeyboardSetup";
import { usePointerApplyState } from "@/hooks/usePointerApplyState";
import { usePointingDevices } from "@/hooks/usePointingDevices";
import { useDeviceTabOrder } from "@/hooks/useDeviceTabOrder";
import { useFadePresence } from "@/hooks/useFadePresence";
import { POINTER_TAB_ORDER_KEY } from "@/constants/storage";
import { accordionStateId } from "@/services/accordionState";

import * as sectionStyles from "@/components/ui/sectionTitle.css";

import { PointerDevicePanel } from "./PointerDevicePanel";
import { PointerScrollPanel } from "./PointerScrollPanel";
import * as styles from "./PointerScrollPanel.css";

const COMMON = "common";
/** Matches the overlay transition in PointerScrollPanel.css. */
const FADE_MS = 180;

/** Pointer & scroll: common settings, then one tab per connected device (like single triggers). */
export const PointerSettingsSection = () => {
  const { i18n } = usePrefs();
  const { profile } = useProfileCtx();
  const connected = usePointingDevices();
  const helper = useMultiKeyboardSetup();
  const apply = usePointerApplyState(helper.status?.connected === true);
  const [selected, setSelected] = useState(COMMON);
  const [tabOrder, setTabOrder] = useDeviceTabOrder(POINTER_TAB_ORDER_KEY);
  const applying = connected.some((device) => apply.applying(device.deviceKey));
  const overlay = useFadePresence(applying, FADE_MS);
  if (profile === null) {
    return null;
  }

  const unordered = [
    { id: COMMON, label: i18n.triggerScopeCommon },
    ...connected.map((device) => ({
      id: device.deviceKey,
      label: deviceDisplayName(profile, device.deviceKey, device.productName),
    })),
  ];
  // "Common" stays first; devices follow the saved order.
  const order = applySavedOrder(
    unordered.map((tab) => tab.id),
    [COMMON, ...tabOrder],
  );
  const tabs = [...unordered].sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
  const active = tabs.some((tab) => tab.id === selected) ? selected : COMMON;

  return (
    <>
      {overlay.mounted ? (
        <Modal
          portal
          compact
          className={styles.applyingDialog}
          backdropClassName={overlay.visible ? styles.fadeShown : styles.fadeHidden}
        >
          <span className={styles.applying} role="status">
            <span className={styles.spinnerLarge} aria-hidden />
            {i18n.pointerApplying}
          </span>
        </Modal>
      ) : null}
      <Accordion
        label={i18n.pointerScroll}
        defaultOpen={false}
        stateKey={accordionStateId.mousePointerScroll}
      >
        <div className={sectionStyles.segmentTabsRow}>
          <SegmentTabs
            ariaLabel={i18n.pointerScroll}
            active={active}
            onSelect={setSelected}
            reorder={{
              lockedIds: [COMMON],
              // Unplugged devices keep their place for when they come back.
              onCommit: (ids) =>
                setTabOrder([
                  ...ids.filter((id) => id !== COMMON),
                  ...tabOrder.filter((id) => !ids.includes(id)),
                ]),
              startLabel: i18n.tabReorderStart,
              confirmLabel: i18n.tabReorderConfirm,
              cancelLabel: i18n.cancel,
            }}
            items={tabs}
          />
        </div>
        <SlidePages
          ids={tabs.map((tab) => tab.id)}
          active={active}
          renderPage={(id) => {
            if (id === COMMON) {
              return <PointerScrollPanel />;
            }
            const device = connected.find((d) => d.deviceKey === id);
            return device === undefined ? null : (
              <PointerDevicePanel device={device} helper={helper} onChanged={apply.markChanged} />
            );
          }}
        />
      </Accordion>
      {helper.setupOpen && helper.status !== null ? (
        <MultiKeyboardSetupModal
          status={helper.status}
          installing={helper.busy}
          onClose={helper.closeSetup}
        />
      ) : null}
    </>
  );
};
