import { style } from "@vanilla-extract/css";

export const note = style({
  margin: "0 0 12px",
  fontSize: "0.82rem",
  lineHeight: 1.5,
  whiteSpace: "pre-line",
  wordBreak: "keep-all",
});

export const setup = style({
  margin: "0 0 12px",
});

export const footer = style({
  display: "flex",
  justifyContent: "flex-end",
  marginTop: 12,
});

export const modalSteps = style({
  margin: "4px 0 14px",
});

export const promptBody = style({
  margin: 0,
  fontSize: "0.88rem",
  lineHeight: 1.55,
  whiteSpace: "pre-line",
  wordBreak: "keep-all",
  color: "var(--ink)",
});
