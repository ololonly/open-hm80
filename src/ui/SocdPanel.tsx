import { useEffect, useState } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { SOCD_LAYERS } from './constants';
import { InspectorFooter, Unavailable, type Result } from './Inspector';
import { KEY_LABELS } from './layout';
import type { EditBlock } from './status';

interface Props {
  state: SessionState;
  layer: number;
  selected: readonly number[];
  block: EditBlock | null;
  onShowLayer: (layer: number) => void;
}

const keyName = (key: number) => KEY_LABELS.get(key) ?? `key ${key}`;

/** The pair's badge, as on the board: a digit and its own colour, never colour alone. */
const Badge = ({ pair }: { pair: number }) => (
  <span className={`legend-badge pair${pair + 1}`} aria-hidden="true">
    {pair + 1}
  </span>
);

/**
 * SOCD pairs of the layer shown: while both keys of a pair are held, the last one pressed wins, and releasing it
 * brings the other back. The keyboard keeps two pairs on each of its first three layers, in its global settings.
 */
export function SocdPanel({ state, layer, selected, block, onShowLayer }: Props) {
  const [note, setNote] = useState<Result | null>(null);
  useEffect(() => setNote(null), [layer, selected]);

  if (layer >= SOCD_LAYERS) {
    return (
      <section className="panel">
        {[0, 1].map((pair) => (
          <div className="slot empty off" key={pair}>
            <Badge pair={pair} /> Pair {pair + 1} · not available on this layer
          </div>
        ))}
        <button onClick={() => onShowLayer(0)}>
          Show {state.profile?.names[0] ?? 'Layer 1'}
        </button>
      </section>
    );
  }

  const pairs = state.liveSettings ? state.socd?.[layer] : undefined;
  const run = async (sent: Promise<void>, done: string) => {
    try {
      await sent;
    } catch (e) {
      setNote({ text: e instanceof Error ? e.message : String(e), tone: 'warn' });
      return;
    }
    setNote({ text: `${done} The keyboard picks it up within a second.`, tone: 'ok' });
  };
  const two = selected.length === 2 ? ([selected[0]!, selected[1]!] as const) : null;

  return (
    <section className="panel">
      <Unavailable block={block}>
        {[0, 1].map((pair) => {
          const keys = pairs?.[pair];
          return (
            <div className={`slot${keys ? '' : ' empty'}`} key={pair}>
              <div className="slot-head">
                <Badge pair={pair} />
                <span className="fact">Pair {pair + 1}</span>
                {!keys && <span className="faint">· {pairs ? 'empty' : 'not read yet'}</span>}
              </div>
              {keys ? (
                <div className="slot-keys">
                  <span className="keycap">{keyName(keys[0])}</span>
                  <span aria-label="paired with">↔</span>
                  <span className="keycap">{keyName(keys[1])}</span>
                  <span className="spacer" />
                  <button onClick={() => void run(session.clearSocdPair(layer, pair), `Pair ${pair + 1} removed.`)}>
                    Remove
                  </button>
                </div>
              ) : pairs ? (
                <button
                  className={two ? 'primary' : undefined}
                  disabled={!two}
                  onClick={() =>
                    two &&
                    void run(
                      session.setSocdPair(layer, pair, two[0], two[1]),
                      `${keyName(two[0])} ↔ ${keyName(two[1])} set as pair ${pair + 1}.`,
                    )
                  }
                >
                  {two ? `Pair ${keyName(two[0])} ↔ ${keyName(two[1])}` : 'Select 2 keys to make a pair'}
                </button>
              ) : null}
            </div>
          );
        })}
        <p className="caption">
          {pairs
            ? 'Two pairs per layer, on layers 1–3. Both keys must have the same travel. A key can be in one pair only.'
            : 'The keyboard reports its SOCD pairs only while syncing. They appear here once it syncs.'}
        </p>
      </Unavailable>
      <InspectorFooter
        result={note ?? (pairs && !block && !two ? { text: 'Select two keys on the board, then pair them in a free slot.' } : null)}
      />
    </section>
  );
}
