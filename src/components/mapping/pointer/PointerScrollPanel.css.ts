import { keyframes, style } from "@vanilla-extract/css";

export const scopeNote = style({
  margin: "0 0 10px",
  fontSize: "0.82rem",
  lineHeight: 1.45,
  whiteSpace: "pre-line",
});

const spin = keyframes({ to: { transform: "rotate(360deg)" } });

export const applying = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "0.75rem",
  fontSize: "0.95rem",
  fontWeight: 600,
  color: "var(--ink)",
  flexShrink: 0,
});

/** Centered "applying" overlay (blocks the panel until the helper confirms). */
export const applyingDialog = style({
  width: "auto",
  minWidth: "11rem",
  placeItems: "center",
  padding: "1.25rem 1.75rem",
});

/** Applying overlay fade (180 ms, see FADE_MS). */
export const fadeHidden = style({
  opacity: 0,
  transition: "opacity 180ms ease",
});
export const fadeShown = style([fadeHidden, { opacity: 1 }]);

export const spinner = style({
  width: "0.8rem",
  height: "0.8rem",
  borderRadius: "50%",
  border: "2px solid color-mix(in srgb, var(--muted) 35%, transparent)",
  borderTopColor: "var(--accent)",
  animation: `${spin} 0.7s linear infinite`,
});

export const spinnerLarge = style([spinner, { width: "1.5rem", height: "1.5rem", borderWidth: 3 }]);

/** Label column sized to the longest label, controls right after it. */
export const deviceGrid = style({
  display: "grid",
  gridTemplateColumns: "max-content minmax(0, 22rem)",
  columnGap: "1.25rem",
  rowGap: "0.5rem",
  alignItems: "center",
});

export const deviceLabel = style({
  fontSize: "0.86rem",
  fontWeight: 600,
});

export const deviceLabelNested = style([deviceLabel, { paddingLeft: "0.875rem" }]);

/** Short explanation after a subheading (same line). */
export const groupHint = style({
  marginLeft: "0.5rem",
  fontSize: "0.78rem",
  fontWeight: 400,
});

/** Full-width subheading inside the device grid. */
export const deviceGroup = style({
  gridColumn: "1 / -1",
  // Zero width: a long heading (with its hint) must not widen the label column.
  width: 0,
  whiteSpace: "nowrap",
  marginTop: "0.375rem",
  fontSize: "0.86rem",
  fontWeight: 600,
});

export const deviceControl = style({
  display: "flex",
  alignItems: "center",
  gap: "0.625rem",
  minWidth: 0,
});

export const scaleRange = style({
  flex: 1,
  minWidth: 0,
});

export const scaleValue = style({
  fontSize: "0.82rem",
  fontVariantNumeric: "tabular-nums",
  minWidth: "6.5rem",
  textAlign: "left",
});

export const rotationChoices = style({
  display: "flex",
  gap: "0.25rem",
  flexShrink: 0,
});

export const rotationSetup = style({
  marginTop: 10,
  display: "flex",
  flexDirection: "column",
  alignItems: "flex-start",
  gap: 6,
});
