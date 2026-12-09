import { useEffect, useRef, useState, type ChangeEvent } from "react";

/**
 * Slider value that follows the drag locally and is committed once, when the pointer
 * is released (or a key / focus change ends a keyboard adjustment).
 */
export const useCommitOnRelease = (value: number, onCommit: (value: number) => void) => {
  const [draft, setDraft] = useState<number | null>(null);
  const draftRef = useRef<number | null>(null);
  const commitRef = useRef(onCommit);
  commitRef.current = onCommit;
  const valueRef = useRef(value);
  valueRef.current = value;

  // Keep showing the committed value until the saved profile catches up (no snap back).
  const awaitingRef = useRef(false);
  useEffect(() => {
    if (awaitingRef.current) {
      awaitingRef.current = false;
      draftRef.current = null;
      setDraft(null);
    }
  }, [value]);

  const commit = () => {
    const next = draftRef.current;
    if (next === null || awaitingRef.current) {
      return;
    }
    if (next === valueRef.current) {
      draftRef.current = null;
      setDraft(null);
      return;
    }
    awaitingRef.current = true;
    commitRef.current(next);
    // Save failed or value came back unchanged: stop waiting.
    window.setTimeout(() => {
      if (awaitingRef.current) {
        awaitingRef.current = false;
        draftRef.current = null;
        setDraft(null);
      }
    }, 1500);
  };

  // The release can land outside the slider: listen on the window while dragging.
  const releaseRef = useRef<(() => void) | null>(null);
  useEffect(() => () => releaseRef.current?.(), []);

  return {
    value: draft ?? value,
    inputProps: {
      onChange: (event: ChangeEvent<HTMLInputElement>) => {
        const next = Number(event.target.value);
        draftRef.current = next;
        setDraft(next);
      },
      onPointerDown: () => {
        releaseRef.current?.();
        const up = () => {
          releaseRef.current?.();
          commit();
        };
        window.addEventListener("pointerup", up);
        window.addEventListener("pointercancel", up);
        releaseRef.current = () => {
          window.removeEventListener("pointerup", up);
          window.removeEventListener("pointercancel", up);
          releaseRef.current = null;
        };
      },
      onKeyUp: commit,
      onBlur: commit,
    },
  };
};
