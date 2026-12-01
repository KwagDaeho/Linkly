import { arrowHead, fitPoints, trimPathEnd } from "@/domain/gesture/fit";
import type { GesturePoint } from "@/types/profile/gesture";

import * as styles from "./GesturePanel.css";

const W = 56;
const H = 36;

/** Small preview of a gesture: start dot, line, filled arrow head at the end. */
export const GestureThumbnail = ({ points }: { points: GesturePoint[] }) => {
  const fitted = fitPoints(points, W, H, 5);
  const start = fitted[0];
  const head = arrowHead(fitted, 5);
  const line = head === null ? fitted : trimPathEnd(fitted, 2.5);
  return (
    <svg className={styles.thumb} viewBox={`0 0 ${W} ${H}`} aria-hidden>
      <polyline
        points={line.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" ")}
        fill="none"
        stroke="currentColor"
        strokeOpacity={0.7}
        strokeWidth={1.8}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {head !== null ? (
        // Filled head; head and start dot are solid while the line is softer.
        <polygon
          points={head.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" ")}
          fill="currentColor"
          stroke="currentColor"
          strokeWidth={0.8}
          strokeLinejoin="round"
        />
      ) : null}
      {start !== undefined ? <circle cx={start.x} cy={start.y} r={2.6} fill="currentColor" /> : null}
    </svg>
  );
};
