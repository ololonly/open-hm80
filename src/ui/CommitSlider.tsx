import { useEffect, useState } from 'react';

interface Props {
  id?: string;
  min?: number;
  max: number;
  value: number;
  disabled?: boolean;
  /** Called while dragging, for previews. */
  onInput?: (value: number) => void;
  /** Called once when the user lets go, so each change is written to the keyboard a single time. */
  onCommit: (value: number) => void;
}

/** A range input that reports its value when the gesture ends rather than on every step. */
export function CommitSlider({ id, min = 0, max, value, disabled, onInput, onCommit }: Props) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft !== value) onCommit(draft);
  };
  return (
    <input
      id={id}
      type="range"
      min={min}
      max={max}
      value={draft}
      disabled={disabled}
      onChange={(e) => {
        const v = Number(e.target.value);
        setDraft(v);
        onInput?.(v);
      }}
      onPointerUp={commit}
      onKeyUp={commit}
      onBlur={commit}
    />
  );
}
