import { useEffect, useId, useState } from 'react';
import type { ActionGroup, KeyRecord, Modes, ProfileView, SessionState } from '../session/session';
import { session } from '../session/useSession';
import { isRemapped, modeProblem, sameAction } from './format';
import { InspectorFooter } from './Inspector';
import { KEY_LABELS } from './layout';

interface Props {
  state: SessionState;
  profile: ProfileView;
  layer: number;
  selected: readonly number[];
}

type Note = { text: string; warn: boolean } | null;
type Slots = readonly [readonly number[] | null, readonly number[] | null];

/**
 * What the selected keys do on the layer shown: an action from the core's catalog in a key mode (Press is a plain
 * key), or their default. The catalog fills the action slot that is chosen; modes with two actions have two.
 */
export function KeysPanel({ state, profile, layer, selected }: Props) {
  const id = useId();
  const [groups, setGroups] = useState<ActionGroup[]>([]);
  const [modes, setModes] = useState<Modes | null>(null);
  const [mode, setMode] = useState(0);
  const [slots, setSlots] = useState<Slots>([null, null]);
  const [slot, setSlot] = useState<0 | 1>(0);
  const [count, setCount] = useState(10);
  const [time, setTime] = useState(10);
  const [jitter, setJitter] = useState(false);
  const [picking, setPicking] = useState(false);
  const [note, setNote] = useState<Note>(null);

  useEffect(() => {
    const failed = (e: unknown) => setNote({ text: String(e), warn: true });
    session.getActions().then(setGroups, failed);
    session.getModes().then(setModes, failed);
  }, []);
  useEffect(() => setNote(null), [selected, layer]);

  const first = selected[0];
  const current = first === undefined ? null : profile.keys[layer]![first]!;
  const settable = (m: number) => m === 0 || !!modes?.modes.some((spec) => spec.mode === m);

  // Show the first selected key's mode and values. A plain key leaves the chosen action as it is.
  useEffect(() => {
    const key: KeyRecord | undefined = first === undefined ? undefined : profile.keys[layer]?.[first];
    if (!key) return;
    const own = key.mode !== 0 && modes?.modes.some((spec) => spec.mode === key.mode);
    setMode(own ? key.mode : 0);
    setSlots((s) => (own ? [key.action, key.action2] : [s[0], null]));
    setSlot(0);
    setCount(key.count);
    setTime(key.time);
    setJitter(key.jitter);
    // Only when another key or layer is shown, not when the profile changes after an edit.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first, layer, modes]);

  const spec = modes?.modes.find((m) => m.mode === mode) ?? null;
  const press = mode === 0;
  const chosen = slots[slot];
  const choose = (action: readonly number[] | null) =>
    setSlots(slot === 0 ? [action, slots[1]] : [slots[0], action]);

  // Press to pick: the next key pressed on the keyboard chooses what that key sends out of the box.
  const pressed = state.realtime?.triggered ? state.realtime.key : null;
  useEffect(() => {
    if (!picking || pressed === null) return;
    const key = profile.keys[0]?.[pressed];
    if (key) choose(key.factory);
    setPicking(false);
    setNote(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picking, pressed, profile]);

  const labelOf = (action: readonly number[]) =>
    groups.flatMap((g) => g.actions).find((a) => sameAction(a.action, action))?.label ?? '?';
  const keysText = `${selected.length} key${selected.length === 1 ? '' : 's'}`;
  const locked = selected.some((k) => !settable(profile.keys[layer]![k]!.mode));
  const problem = !spec || press ? null : modeProblem(spec, slots, count, time, modes!);

  const run = async (sent: Promise<void>, done: string) => {
    try {
      await sent;
    } catch (e) {
      setNote({ text: e instanceof Error ? e.message : String(e), warn: true });
      return;
    }
    setNote({
      text:
        `${done} ${keysText} on ${profile.names[layer]}. ` +
        (state.phase === 'active' ? 'The keyboard picks it up within a second.' : 'It is sent when you start syncing.'),
      warn: false,
    });
  };

  const apply = () => {
    if (press) {
      if (chosen) void run(session.assignAction(layer, selected, chosen), `${labelOf(chosen)} set on`);
    } else if (spec && slots[0]) {
      const values = { mode, action: slots[0], action2: spec.action2 ? slots[1] : null, count, time, jitter };
      void run(session.setKeyMode(layer, selected, values), `${spec.name} set on`);
    }
  };

  const describe = (key: KeyRecord) => {
    const own = modes?.modes.find((m) => m.mode === key.mode);
    if (!own) return `${key.modeName} (sends ${key.label} and ${key.label2}). Only Restore default can change it`;
    return [
      `${own.action} ${key.label}`,
      own.action2 && `${own.action2} ${key.label2}`,
      own.count && `${own.count} ${key.count}`,
      own.time && `${own.time} ${key.time} ms`,
    ]
      .filter(Boolean)
      .join(', ');
  };
  const blocked = locked ? 'A selected key has a mode only Restore default can change.' : problem;
  const shown = note ?? (blocked && selected.length ? { text: blocked, warn: false } : null);

  return (
    <section className="panel">
      <h2>Keys</h2>
      <p className="note">
        {current && first !== undefined ? (
          current.mode === 0 ? (
            <>
              {KEY_LABELS.get(first)} on {profile.names[layer]} sends <span className="fact">{current.label}</span>
              {isRemapped(current) ? ` (out of the box: ${labelOf(current.factory)})` : ' (default)'}.
            </>
          ) : (
            <>
              {KEY_LABELS.get(first)} on {profile.names[layer]} is <span className="fact">{current.modeName}</span>:{' '}
              {describe(current)}.
            </>
          )
        ) : (
          'Select keys on the keyboard above, then choose what they send. Shift-click adds to the selection.'
        )}
      </p>
      <div className="field">
        <label htmlFor={`${id}-mode`}>Key mode</label>
        <select
          id={`${id}-mode`}
          value={mode}
          onChange={(e) => (setMode(Number(e.target.value)), setSlot(0), setNote(null))}
        >
          {modes?.modes.map((m) => (
            <option key={m.mode} value={m.mode}>
              {m.name}
            </option>
          ))}
        </select>
      </div>
      {spec && !press && (
        <>
          <div className="row">
            {([spec.action, spec.action2] as const).map(
              (name, i) =>
                name && (
                  <button
                    key={name}
                    aria-pressed={slot === i}
                    onClick={() => (setSlot(i as 0 | 1), setPicking(false))}
                    title="The catalog below and Press a key to pick fill this one"
                  >
                    {name}: {slots[i] ? labelOf(slots[i]) : '—'}
                  </button>
                ),
            )}
          </div>
          {spec.count && (
            <div className="field">
              <label htmlFor={`${id}-count`}>{spec.count}</label>
              <input
                id={`${id}-count`}
                type="number"
                min={modes!.count[0]}
                max={modes!.count[1]}
                value={Number.isNaN(count) ? '' : count}
                onChange={(e) => (setCount(e.target.valueAsNumber), setNote(null))}
              />
            </div>
          )}
          {spec.time && (
            <div className="field">
              <label htmlFor={`${id}-time`}>{spec.time}</label>
              <input
                id={`${id}-time`}
                type="number"
                min={modes!.time[0]}
                max={modes!.time[1]}
                value={Number.isNaN(time) ? '' : time}
                onChange={(e) => (setTime(e.target.valueAsNumber), setNote(null))}
              />
              <output htmlFor={`${id}-time`}>ms</output>
            </div>
          )}
        </>
      )}
      <label className="check">
        <input
          type="checkbox"
          checked={!!spec?.jitter && jitter}
          disabled={!spec?.jitter}
          onChange={(e) => (setJitter(e.target.checked), setNote(null))}
        />
        <span className={spec?.jitter ? undefined : 'dim'}>Random 1–5 ms delay{spec?.jitter ? '' : ' (not for this mode)'}</span>
      </label>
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
                onClick={() => (choose(chosen && sameAction(chosen, action) ? null : action), setPicking(false), setNote(null))}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      ))}
      <InspectorFooter result={shown && { text: shown.text, tone: note ? (note.warn ? 'warn' : 'ok') : undefined }}>
        <button
          className="primary"
          disabled={!selected.length || locked || (press ? !chosen : !spec || problem !== null)}
          onClick={apply}
        >
          {press ? (chosen ? `Assign ${labelOf(chosen)}` : 'Assign') : `Apply ${spec?.name ?? ''}`}
          {selected.length ? ` to ${keysText}` : ''}
        </button>
        <button
          disabled={!selected.length}
          onClick={() => (setMode(0), setSlots([null, null]), void run(session.restoreKeys(layer, selected), 'Restored'))}
        >
          Restore default
        </button>
      </InspectorFooter>
    </section>
  );
}
