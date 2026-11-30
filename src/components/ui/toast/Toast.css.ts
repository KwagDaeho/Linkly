import { keyframes, style } from "@vanilla-extract/css";

export const host = style({
  position: "fixed",
  left: "50%",
  bottom: 28,
  transform: "translateX(-50%)",
  zIndex: 10000,
  pointerEvents: "none",
  maxWidth: "min(22rem, calc(100vw - 32px))",
});

/** Chat-bubble pop: grows from the bottom with a slight overshoot. */
const popIn = keyframes({
  "0%": { opacity: 0, transform: "translateY(10px) scale(0.6)" },
  "60%": { opacity: 1, transform: "translateY(-2px) scale(1.04)" },
  "80%": { transform: "translateY(0) scale(0.985)" },
  "100%": { opacity: 1, transform: "translateY(0) scale(1)" },
});

const popOut = keyframes({
  "0%": { opacity: 1, transform: "translateY(0) scale(1)" },
  "100%": { opacity: 0, transform: "translateY(6px) scale(0.85)" },
});

const fadeIn = keyframes({ from: { opacity: 0 }, to: { opacity: 1 } });
const fadeOut = keyframes({ from: { opacity: 1 }, to: { opacity: 0 } });

export const toast = style({
  margin: 0,
  padding: "10px 16px",
  borderRadius: 14,
  border: "1px solid var(--line)",
  background: "var(--panel-solid)",
  color: "var(--ink)",
  fontSize: "0.88rem",
  fontWeight: 600,
  lineHeight: 1.35,
  textAlign: "center",
  // `\n` in a message is a line break.
  whiteSpace: "pre-line",
  boxShadow: "0 8px 28px var(--toast-shadow)",
  transformOrigin: "50% 100%",
  animation: `${popIn} 360ms cubic-bezier(0.34, 1.4, 0.64, 1) both`,
  selectors: {
    "&[data-leaving]": {
      animation: `${popOut} 220ms ease-in both`,
    },
  },
  "@media": {
    "(prefers-reduced-motion: reduce)": {
      animation: `${fadeIn} 160ms ease-out both`,
      selectors: {
        "&[data-leaving]": {
          animation: `${fadeOut} 160ms ease-in both`,
        },
      },
    },
  },
});
