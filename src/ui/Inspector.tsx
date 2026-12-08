import { createContext, useContext, useEffect, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

/** The inspector's result line: teal when something was applied, amber when refused, grey for a hint. */
export interface Result {
  text: string;
  tone?: 'ok' | 'warn';
}

export const InspectorContext = createContext<{ actions: HTMLElement | null; setResult: (r: Result | null) => void }>({
  actions: null,
  setResult: () => {},
});

/**
 * What a panel puts in the inspector's fixed footer: its result text, shown in the permanent result line, and its
 * buttons, rendered below it. The line keeps its room, so a long refusal never moves the buttons.
 */
export function InspectorFooter({ result, children }: { result: Result | null; children?: ReactNode }) {
  const { actions, setResult } = useContext(InspectorContext);
  const text = result?.text;
  const tone = result?.tone;
  useEffect(() => setResult(text ? { text, tone } : null), [text, tone, setResult]);
  useEffect(() => () => setResult(null), [setResult]);
  return actions && children ? createPortal(children, actions) : null;
}
