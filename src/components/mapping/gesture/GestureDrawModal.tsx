import { useEffect, useRef, useState } from "react";

import { mixHex } from "@/domain/color/color";
import { Modal, ModalActions, Muted } from "@/components/ui";
import {
  arrowHead,
  fitPoints,
  MIN_GESTURE_LENGTH,
  pathLength,
  trimPathEnd,
} from "@/domain/gesture/fit";
import { usePrefs } from "@/hooks";
import { useGestureRecording } from "@/hooks/useGestureRecording";
import type { GesturePoint } from "@/types/profile/gesture";

import * as styles from "./GesturePanel.css";

const W = 440;
const H = 260;
const PAD = 40;
/** Arrow head size (px in the drawing space). */
const HEAD = 14;

interface GestureDrawModalProps {
  /** Existing shape (redraw), shown until a new stroke arrives. */
  initial?: GesturePoint[];
  onSave: (points: GesturePoint[]) => void;
  onClose: () => void;
}

/**
 * Shapes are drawn with the gesture keys themselves (same motion as when they are
 * used later); the backend records the stroke while this dialog is open.
 */
export const GestureDrawModal = ({ initial, onSave, onClose }: GestureDrawModalProps) => {
  const { i18n, accentColor, theme } = usePrefs();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [points, setPoints] = useState<GesturePoint[]>([]);
  // The previous shape stays as a faint guide until a new stroke begins.
  const [showInitial, setShowInitial] = useState(true);
  const valid = pathLength(points) >= MIN_GESTURE_LENGTH;

  useGestureRecording(
    (stroke) => {
      if (pathLength(stroke) >= MIN_GESTURE_LENGTH) {
        setPoints(stroke);
      }
    },
    () => {
      setShowInitial(false);
      setPoints([]);
    },
  );

  const shown = fitPoints(
    points.length > 0 ? points : showInitial ? (initial ?? []) : [],
    W,
    H,
    PAD,
  );
  // Start dot and arrow head: the accent shifted toward the text color.
  const markColor = mixHex(accentColor, theme === "dark" ? "#ffffff" : "#1f1a22", 0.45);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (canvas === null || ctx === null || ctx === undefined) {
      return;
    }
    const dpr = window.devicePixelRatio || 1;
    canvas.width = W * dpr;
    canvas.height = H * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    if (shown.length === 0) {
      return;
    }
    ctx.globalAlpha = points.length > 0 ? 1 : 0.45;
    ctx.strokeStyle = accentColor;
    ctx.fillStyle = markColor;
    ctx.lineWidth = 4;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    const head = arrowHead(shown, HEAD);
    // The line stops halfway into the head so its round cap never pokes out.
    const line = head === null ? shown : trimPathEnd(shown, HEAD * 0.5);
    ctx.beginPath();
    ctx.moveTo(line[0]!.x, line[0]!.y);
    for (const p of line.slice(1)) {
      ctx.lineTo(p.x, p.y);
    }
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(shown[0].x, shown[0].y, 5, 0, Math.PI * 2);
    ctx.fill();
    if (head !== null) {
      ctx.beginPath();
      ctx.moveTo(head[0].x, head[0].y);
      ctx.lineTo(head[1].x, head[1].y);
      ctx.lineTo(head[2].x, head[2].y);
      ctx.closePath();
      ctx.fill();
    }
  }, [shown, points.length, accentColor, markColor]);

  // Portal: the trigger section slides with a transform that would trap a fixed modal.
  return (
    <Modal
      portal
      className={styles.drawDialog}
      title={i18n.gestureDrawTitle}
      onBackdropClick={onClose}
      onEscape={onClose}
    >
      <Muted as="p" className={styles.drawHint}>
        {i18n.gestureDrawHint}
      </Muted>
      <canvas ref={canvasRef} className={styles.canvas} />
      <ModalActions
        cancelLabel={i18n.cancel}
        onCancel={onClose}
        confirmLabel={i18n.save}
        onConfirm={() => onSave(points)}
        confirmDisabled={!valid}
      />
    </Modal>
  );
};
