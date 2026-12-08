import { LAYERS } from './constants';
import type { LayerNote } from './status';

interface Props {
  name: (layer: number) => string;
  shown: number;
  /** The layer the keyboard is on, marked with a teal dot. */
  active: number | null;
  /** Whether a tab click also switches the keyboard (except the Fn tab). */
  switches: boolean;
  /** Why the layer does not matter in the open section; the bar is dimmed and says so. */
  dimmed: string | null;
  note: LayerNote | null;
  onChoose: (layer: number) => void;
}

/** The layer shown, as a segmented control, and what a click on it does to the keyboard. */
export function LayerBar({ name, shown, active, switches, dimmed, note, onChoose }: Props) {
  const said = dimmed ? { text: dimmed } : note;
  return (
    <div className="layer-bar">
      <div className={`segmented${dimmed ? ' dimmed' : ''}`} role="tablist" aria-label="Layer shown">
        {Array.from({ length: LAYERS }, (_, i) => (
          <button
            key={i}
            role="tab"
            aria-selected={i === shown}
            title={switches && i < LAYERS - 1 ? `Show ${name(i)} and switch the keyboard to it` : `Show ${name(i)}`}
            onClick={() => onChoose(i)}
          >
            {name(i)}
            {active === i && <span className="on-keyboard" title="The keyboard is on this layer" />}
          </button>
        ))}
      </div>
      {said && (
        <span className={`layer-note${said.warn ? ' warn' : ''}`}>
          {said.active && <span className="on-keyboard" aria-hidden="true" />}
          {said.text}
        </span>
      )}
    </div>
  );
}
