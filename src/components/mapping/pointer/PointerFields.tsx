import type { ChangeEvent, ReactNode } from "react";

import { useCommitOnRelease } from "@/hooks/useCommitOnRelease";

import * as styles from "./PointerScrollPanel.css";

/** Pointer & scroll rows: label column, then the control (common and device tabs alike). */
export const FieldGrid = ({ children }: { children: ReactNode }) => (
  <div className={styles.deviceGrid}>{children}</div>
);

export const Field = ({
  label,
  nested,
  children,
}: {
  label: string;
  /** Sits under a group heading (indented). */
  nested?: boolean;
  children: ReactNode;
}) => (
  <>
    <span className={nested ? styles.deviceLabelNested : styles.deviceLabel}>{label}</span>
    <span className={styles.deviceControl}>{children}</span>
  </>
);

export const FieldGroup = ({ children }: { children: ReactNode }) => (
  <span className={styles.deviceGroup}>{children}</span>
);

type SliderProps = {
  label: string;
  min: number;
  max: number;
  step: number;
  value: number;
  format: (value: number) => string;
};

const Slider = ({
  label,
  min,
  max,
  step,
  value,
  format,
  inputProps,
}: SliderProps & { inputProps: object }) => (
  <>
    <input
      className={styles.scaleRange}
      type="range"
      aria-label={label}
      min={min}
      max={max}
      step={step}
      value={value}
      {...inputProps}
    />
    <span className={styles.scaleValue}>{format(value)}</span>
  </>
);

/** Follows the drag, applied once on release. */
export const ReleaseSlider = (props: SliderProps & { onCommit: (value: number) => void }) => {
  const slider = useCommitOnRelease(props.value, props.onCommit);
  return <Slider {...props} value={slider.value} inputProps={slider.inputProps} />;
};

/** Applied while dragging. */
export const LiveSlider = (props: SliderProps & { onChange: (value: number) => void }) => (
  <Slider
    {...props}
    inputProps={{
      onChange: (event: ChangeEvent<HTMLInputElement>) => props.onChange(Number(event.target.value)),
    }}
  />
);

export const multiplier = (value: number) => `${value.toFixed(2)}×`;
