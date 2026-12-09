import { createContext, useContext, useEffect, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type { EditBlock } from './status';

/** The inspector's result line: teal when something was applied, amber when refused, grey for a hint. */
export interface Result {
  text: string;
  tone?: 'ok' | 'warn';
}

export const InspectorContext = createContext<{
  actions: HTMLElement | null;
  setResult: (r: Result | null) => void;
  /** Leave the workspace for the pairing screen. */
  reviewPairing: () => void;
}>({
  actions: null,
  setResult: () => {},
  reviewPairing: () => {},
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

/**
 * Controls the core would refuse right now: the reason in text and, where there is one, the way out above them, the
 * controls dimmed but in place. Buttons a panel puts in the footer are outside and need disabling there.
 */
export function Unavailable({ block, children }: { block: EditBlock | null; children: ReactNode }) {
  const { reviewPairing } = useContext(InspectorContext);
  if (!block) return children;
  return (
    <>
      <div className="notice">
        <p>{block.text}</p>
        {block.pairing && (
          <button className="warn" onClick={reviewPairing}>
            Review pairing
          </button>
        )}
      </div>
      <fieldset className="unavailable" disabled>
        {children}
      </fieldset>
    </>
  );
}
