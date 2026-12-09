/** Reference DPI at 1.0× pointer multiplier (display-only). */
export const POINTER_REF_DPI = 1000;
/** px per notch at 1.0× — keep in sync with inject::SCROLL_BASE_*_PX */
export const SCROLL_BASE_VERTICAL_PX = 36;
export const SCROLL_BASE_HORIZONTAL_PX = 36;

export const DEFAULT_LONG_PRESS_MS = 450;

/** Desk rotations a mouse / trackball can be set to (clockwise degrees). */
export const POINTER_ROTATIONS = [0, 90, 180, 270] as const;
/** Per-device extra horizontal / vertical multiplier range (on top of the speed). */
export const POINTER_AXIS_SCALE_MIN = 1;
export const POINTER_AXIS_SCALE_MAX = 5;
