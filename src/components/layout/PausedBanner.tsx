import { usePrefs, useProfileCtx } from "@/hooks";

import * as styles from "./UpdateBanner.css";

/** Tray "Pause Linkly" is on: say so here, since nothing will fire. */
export const PausedBanner = () => {
  const { i18n } = usePrefs();
  const { profile } = useProfileCtx();
  if (profile === null || profile.enabled) {
    return null;
  }
  return (
    <div className={styles.banner} role="status">
      <span className={styles.text}>{i18n.pausedNotice}</span>
    </div>
  );
};
