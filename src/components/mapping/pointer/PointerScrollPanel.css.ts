import { keyframes, style } from "@vanilla-extract/css";

export const scopeNote = style({
  margin: "0 0 10px",
  fontSize: "0.82rem",
  lineHeight: 1.45,
  whiteSpace: "pre-line",
});

export const sectionTitle = style({
  margin: "18px 0 6px",
  fontSize: "0.92rem",
  fontWeight: 600,
});

export const deviceList = style({
  display: "flex",
  flexDirection: "column",
  gap: "0.5rem",
});

export const deviceCard = style({
  padding: "0.625rem 0.75rem",
  borderRadius: "var(--radius)",
  border: "1px solid var(--line)",
  background: "var(--panel)",
});

export const deviceName = style({
  display: "flex",
  alignItems: "center",
  gap: "0.625rem",
  margin: "0 0 0.5rem",
  fontSize: "0.92rem",
  fontWeight: 600,
});

export const deviceNameText = style({
  minWidth: 0,
  overflow: "hidden",
  textOverflow: "ellipsis",
  whiteSpace: "nowrap",
});

const spin = keyframes({ to: { transform: "rotate(360deg)" } });

export const applying = style({
  display: "inline-flex",
  alignItems: "center",
  gap: "0.375rem",
  fontSize: "0.78rem",
  fontWeight: 500,
  color: "var(--muted)",
  flexShrink: 0,
});

export const spinner = style({
  width: "0.8rem",
  height: "0.8rem",
  borderRadius: "50%",
  border: "2px solid color-mix(in srgb, var(--muted) 35%, transparent)",
  borderTopColor: "var(--accent)",
  animation: `${spin} 0.7s linear infinite`,
});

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

/** Full-width subheading inside the device grid. */
export const deviceGroup = style({
  gridColumn: "1 / -1",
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
  minWidth: "3.2rem",
  textAlign: "right",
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
