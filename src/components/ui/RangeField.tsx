import { useCommitOnRelease } from "@/hooks/useCommitOnRelease";

interface RangeFieldProps {
  label: string;
  /** Current value as shown after the label. */
  display: string;
  min: number;
  max: number;
  step: number;
  value: number;
  onChange: (value: number) => void;
}

/** Labeled slider: "label display" above the range input. */
export const RangeField = (props: RangeFieldProps) => (
  <label>
    {props.label} {props.display}
    <input
      type="range"
      min={props.min}
      max={props.max}
      step={props.step}
      value={props.value}
      onChange={(event) => props.onChange(Number(event.target.value))}
    />
  </label>
);

interface ReleaseRangeFieldProps {
  label: string;
  /** Text after the label for a value (follows the drag). */
  format: (value: number) => string;
  min: number;
  max: number;
  step: number;
  value: number;
  /** Called once per drag, on release. */
  onCommit: (value: number) => void;
}

/** RangeField that applies its value when the slider is released, not while dragging. */
export const ReleaseRangeField = (props: ReleaseRangeFieldProps) => {
  const slider = useCommitOnRelease(props.value, props.onCommit);
  return (
    <label>
      {props.label} {props.format(slider.value)}
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={slider.value}
        {...slider.inputProps}
      />
    </label>
  );
};
