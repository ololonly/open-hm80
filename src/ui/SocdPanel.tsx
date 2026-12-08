import { useEffect, useState } from 'react';
import type { SessionState } from '../session/session';
import { session } from '../session/useSession';
import { SOCD_LAYERS } from './constants';
import { InspectorFooter } from './Inspector';
import { KEY_LABELS } from './layout';

interface Props {
  state: SessionState;
  layer: number;
  selected: readonly number[];
}

type Note = { text: string; warn: boolean } | null;

const keyName = (key: number) => KEY_LABELS.get(key) ?? `key ${key}`;

/**
 * SOCD pairs of the layer shown: while both keys of a pair are held, the last one pressed wins, and releasing it
 * brings the other back. The keyboard keeps two pairs on each of its first three layers, in its global settings.
 */
export function SocdPanel({ state, layer, selected }: Props) {
  const [note, setNote] = useState<Note>(null);
  useEffect(() => setNote(null), [layer, selected]);

  const intro = (
    <p className="note">
      While both keys of a pair are held, the last one pressed wins; releasing it brings the other back.
    </p>
  );
  if (layer >= SOCD_LAYERS) {
    return (
      <section className="panel">
        <h2>SOCD</h2>
        {intro}
        <p>The keyboard keeps SOCD pairs on the first three layers only.</p>
      </section>
    );
  }
  const pairs = state.socd?.[layer];
  if (!state.liveSettings || !pairs) {
    return (
      <section className="panel">
        <h2>SOCD</h2>
        {intro}
        <p>SOCD pairs are read from the keyboard itself, which only reports them while syncing. They appear here once the keyboard syncs.</p>
      </section>
    );
  }

  const run = async (sent: Promise<void>, done: string) => {
    try {
      await sent;
    } catch (e) {
      setNote({ text: e instanceof Error ? e.message : String(e), warn: true });
      return;
    }
    setNote({ text: `${done} The keyboard picks it up within a second.`, warn: false });
  };
  const two = selected.length === 2 ? ([selected[0]!, selected[1]!] as const) : null;

  return (
    <section className="panel">
      <h2>SOCD</h2>
      <h3>{state.profile?.names[layer] ?? `Layer ${layer + 1}`}</h3>
      {intro}
      {pairs.map((keys, pair) => (
        <div className="row" key={pair}>
          <span className="fact">Pair {pair + 1}: </span>
          {keys ? (
            <>
              {keyName(keys[0])} ↔ {keyName(keys[1])}{' '}
              <button onClick={() => void run(session.clearSocdPair(layer, pair), `Pair ${pair + 1} cleared.`)}>
                Clear
              </button>
            </>
          ) : (
            <>
              <span className="dim">empty</span>{' '}
              <button
                disabled={!two}
                title={two ? undefined : 'Select exactly two keys on the keyboard above'}
                onClick={() =>
                  two &&
                  void run(
                    session.setSocdPair(layer, pair, two[0], two[1]),
                    `${keyName(two[0])} ↔ ${keyName(two[1])} set as pair ${pair + 1}.`,
                  )
                }
              >
                Pair the 2 selected keys
              </button>
            </>
          )}
        </div>
      ))}
      <InspectorFooter result={note && { text: note.text, tone: note.warn ? 'warn' : 'ok' }} />
    </section>
  );
}
