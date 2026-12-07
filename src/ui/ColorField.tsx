import { useEffect, useRef, useState } from 'react';

interface Props {
  id?: string;
  /** #rrggbb */
  value: string;
  /** Called once when the picker is closed with a new color. */
  onCommit: (hex: string) => void;
}

/**
 * A color input that reports once, when the picker closes. React's onChange fires for every movement inside
 * the picker; the DOM's own `change` event fires at the end, which is when the keyboard should be written.
 */
export function ColorField({ id, value, onCommit }: Props) {
  const ref = useRef<HTMLInputElement>(null);
  const [draft, setDraft] = useState(value);
  const latest = useRef({ value, onCommit });
  latest.current = { value, onCommit };

  useEffect(() => setDraft(value), [value]);
  useEffect(() => {
    const input = ref.current;
    if (!input) return;
    const commit = () => {
      if (input.value !== latest.current.value) latest.current.onCommit(input.value);
    };
    input.addEventListener('change', commit);
    return () => input.removeEventListener('change', commit);
  }, []);

  return <input ref={ref} id={id} type="color" value={draft} onChange={(e) => setDraft(e.target.value)} />;
}
