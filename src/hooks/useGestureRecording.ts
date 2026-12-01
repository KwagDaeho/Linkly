import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

import { setGestureRecording } from "@/services/tauri";
import type { GesturePoint } from "@/types/profile/gesture";

/**
 * While mounted, the backend records gesture strokes: `onStart` when the gesture key
 * starts a new stroke, `onStroke` with the finished points.
 */
export const useGestureRecording = (
  onStroke: (points: GesturePoint[]) => void,
  onStart?: () => void,
) => {
  const onStrokeRef = useRef(onStroke);
  onStrokeRef.current = onStroke;
  const onStartRef = useRef(onStart);
  onStartRef.current = onStart;

  useEffect(() => {
    void setGestureRecording(true).catch(() => undefined);
    const off = listen<GesturePoint[]>("gesture-recorded", (event) => {
      onStrokeRef.current(event.payload);
    });
    const offStart = listen("gesture-recording-started", () => onStartRef.current?.());
    return () => {
      void off.then((un) => un());
      void offStart.then((un) => un());
      void setGestureRecording(false).catch(() => undefined);
    };
  }, []);
};
