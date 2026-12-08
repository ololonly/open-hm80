import { useEffect, useState } from 'react';
import type { ActionGroup, ProfileView, SessionState } from '../session/session';
import { session } from '../session/useSession';
import { isRemapped, sameAction } from './format';
import { KEY_LABELS } from './layout';

interface Props {
  state: SessionState;
  profile: ProfileView;
  layer: number;
  selected: readonly number[];
}

type Note = { text: string; warn: boolean } | null;

/** What the selected keys send on the layer shown: an action from the core's catalog, or their default. */
export function KeysPanel({ state, profile, layer, selected }: Props) {
  const [groups, setGroups] = useState<ActionGroup[]>([]);
  const [chosen, setChosen] = useState<readonly number[] | null>(null);
  const [picking, setPicking] = useState(false);
  const [note, setNote] = useState<Note>(null);

  useEffect(() => {
    session.getActions().then(setGroups, (e: unknown) => setNote({ text: String(e), warn: true }));
  }, []);
  useEffect(() => setNote(null), [selected, layer]);

  // Press to pick: the next key pressed on the keyboard chooses what that key sends out of the box.
  const pressed = state.realtime?.triggered ? state.realtime.key : null;
  useEffect(() => {
    if (!picking || pressed === null) return;
    const key = profile.keys[0]?.[pressed];
    if (key) setChosen(key.factory);
    setPicking(false);
    setNote(null);
  }, [picking, pressed, profile]);

  const labelOf = (action: readonly number[]) =>
    groups.flatMap((g) => g.actions).find((a) => sameAction(a.action, action))?.label ?? '?';
  const first = selected[0];
  const current = first === undefined ? null : profile.keys[layer]![first]!;
  const count = `${selected.length} key${selected.length === 1 ? '' : 's'}`;

  const run = async (sent: Promise<void>, done: string) => {
    try {
      await sent;
    } catch (e) {
      setNote({ text: e instanceof Error ? e.message : String(e), warn: true });
      return;
    }
    setNote({
      text:
        `${done} ${count} on ${profile.names[layer]}. ` +
        (state.phase === 'active' ? 'The keyboard picks it up within a second.' : 'It is sent when you start syncing.'),
      warn: false,
    });
  };

  return (
    <section className="panel">
      <h2>Keys</h2>
      <p className="note">
        {current && first !== undefined ? (
          <>
            {KEY_LABELS.get(first)} on {profile.names[layer]} sends <span className="fact">{current.label}</span>
            {isRemapped(current) ? ` (out of the box: ${labelOf(current.factory)})` : ' (default)'}
            {current.mode !== 0 && '. It has a key mode, which assigning replaces'}.
          </>
        ) : (
          'Select keys on the keyboard above, then choose what they send. Shift-click adds to the selection.'
        )}
      </p>
      <div className="row">
        <button
          aria-pressed={picking}
          disabled={state.phase === 'disconnected'}
          onClick={() => setPicking(!picking)}
          title="Choose a key's own action by pressing it on the keyboard"
        >
          {picking ? 'Press a key on the keyboard…' : 'Press a key to pick'}
        </button>
      </div>
      {groups.map((group) => (
        <div key={group.name}>
          <h3>{group.name}</h3>
          <div className="chips">
            {group.actions.map(({ action, label }) => (
              <button
                key={label}
                aria-pressed={chosen !== null && sameAction(chosen, action)}
                onClick={() => (setChosen(chosen && sameAction(chosen, action) ? null : action), setPicking(false), setNote(null))}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      ))}
      <div className="row">
        <button
          className="primary"
          disabled={!selected.length || !chosen}
          onClick={() => chosen && void run(session.assignAction(layer, selected, chosen), `${labelOf(chosen)} set on`)}
        >
          {chosen ? `Assign ${labelOf(chosen)}` : 'Assign'}
          {selected.length ? ` to ${count}` : ''}
        </button>
        <button
          disabled={!selected.length}
          onClick={() => (setChosen(null), void run(session.restoreKeys(layer, selected), 'Restored'))}
        >
          Restore default
        </button>
      </div>
      {note && <p className={`note${note.warn ? ' warn' : ''}`}>{note.text}</p>}
    </section>
  );
}
