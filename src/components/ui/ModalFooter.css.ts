import { globalStyle, style } from "@vanilla-extract/css";

/**
 * Modal footer: a lone button sits bottom-right; with several, the first (cancel)
 * moves to the left edge and the rest (save / confirm) stay on the right.
 */
export const root = style({
  marginTop: 16,
  justifyContent: "flex-end",
});

globalStyle(`${root} > :first-child:not(:only-child)`, {
  marginRight: "auto",
});
