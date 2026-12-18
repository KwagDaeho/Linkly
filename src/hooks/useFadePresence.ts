import { useEffect, useState } from "react";

/**
 * Keep something mounted while it fades: `visible` turns on a frame after mounting (so
 * the opacity transition runs) and off `ms` before unmounting.
 */
export const useFadePresence = (show: boolean, ms: number) => {
  const [mounted, setMounted] = useState(show);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (show) {
      setMounted(true);
      let frame = requestAnimationFrame(() => {
        frame = requestAnimationFrame(() => setVisible(true));
      });
      return () => cancelAnimationFrame(frame);
    }
    setVisible(false);
    const timer = window.setTimeout(() => setMounted(false), ms);
    return () => window.clearTimeout(timer);
  }, [show, ms]);

  return { mounted, visible };
};
