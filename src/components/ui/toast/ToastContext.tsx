import { useEffect, useState, type ReactNode } from "react";

import { subscribeToast } from "@/services/toastBus";

import * as styles from "./Toast.css";

const VISIBLE_MS = 3200;
/** Matches the `popOut` animation length in Toast.css. */
const LEAVE_MS = 220;

type ToastState = { id: number; message: string; leaving: boolean };

/** Renders toasts published via `publishToast` (services/toastBus): pop in, then out. */
export const ToastProvider = ({ children }: { children: ReactNode }) => {
  const [toast, setToast] = useState<ToastState | null>(null);

  // A new message replaces the current one and pops in again (new `id` → remount).
  useEffect(
    () =>
      subscribeToast((message) =>
        setToast((current) => ({ id: (current?.id ?? 0) + 1, message, leaving: false })),
      ),
    [],
  );

  useEffect(() => {
    if (toast === null) {
      return;
    }
    const timer = window.setTimeout(
      () =>
        toast.leaving
          ? setToast(null)
          : setToast({ ...toast, leaving: true }),
      toast.leaving ? LEAVE_MS : VISIBLE_MS,
    );
    return () => window.clearTimeout(timer);
  }, [toast]);

  return (
    <>
      {children}
      {toast !== null ? (
        <div className={styles.host} role="status" aria-live="polite">
          <p
            key={toast.id}
            className={styles.toast}
            data-leaving={toast.leaving ? "" : undefined}
          >
            {toast.message}
          </p>
        </div>
      ) : null}
    </>
  );
};
