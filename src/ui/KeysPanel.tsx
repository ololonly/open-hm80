import { useEffect, useId, useState } from 'react';
import type { ActionGroup, Modes, ProfileView, SessionState } from '../session/session';
import { session } from '../session/useSession';
import { sameAction } from './format';
import { InspectorFooter, Unavailable, type Result } from './Inspector';
import { cellLabels, formOf, formProblem, MIXED, MODE_HELP, nextCell, shownActions, type KeysForm } from './keys';
import type { EditBlock } from './status';

interface Props {
  state: SessionState;
  profile: ProfileView;
  layer: number;
  selected: readonly number[];
  block: EditBlock | null;
}

type Action = readonly number[];

const BLANK: KeysForm = { mode: 0, slots: [null, null], count: 10, time: 10, jitter: false };
const isAction = (a: Action | null | typeof MIXED): a is Action => a !== null && a !== MIXED;
const plural = (n: number) => `${n} key${n === 1 ? '' : 's'}`;

/**
 * What the selected keys do on the layer shown: a key mode with one or two actions from the core's catalog, and its
 * numbers. Fields the keys disagree on show "Mixed" and must be chosen before Apply. Modes the app cannot set
 * (the official app's old Cover mode, unknown ones) are shown and can only be removed.
 */
export function KeysPanel({ state, profile, layer, selected, block }: Props) {
  const id = useId();
  const [groups, setGroups] = useState<ActionGroup[]>([]);
  const [modes, setModes] = useState<Modes | null>(null);
  const [form, setForm] = useState<KeysForm>(BLANK);
  const [cell, setCell] = useState(0);
  const [group, setGroup] = useState('Keys');
  const [query, setQuery] = useState('');
  const [picking, setPicking] = useState(false);
  const [note, setNote] = useState<Result | null>(null);

  useEffect(() => {
    const failed = (e: unknown) => setNote({ text: String(e), tone: 'warn' });
    session.getActions().then(setGroups, failed);
    session.getModes().then(setModes, failed);
  }, []);
  useEffect(() => setNote(null), [selected, layer]);

  const records = selected.map((k) => profile.keys[layer]![k]!);
  const settable = (mode: number) => !!modes?.modes.some((m) => m.mode === mode);
  const legacy = modes ? selected.filter((k) => !settable(profile.keys[layer]![k]!.mode)) : [];

  // Load the form from the selection when other keys or another layer are shown, not when the profile changes after
  // an edit. With nothing selected the last choice stays.
  useEffect(() => {
    const keys = selected.map((k) => profile.keys[layer]![k]!).filter((k) => settable(k.mode));
    if (keys.length) setForm(formOf(keys));
    setCell(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, layer, modes]);

  const spec = form.mode === MIXED ? null : (modes?.modes.find((m) => m.mode === form.mode) ?? null);
  const cells = spec ? cellLabels(spec) : ['Action'];
  const active = Math.min(cell, cells.length - 1);

  const choose = (action: Action | null) => {
    const slots = (active === 0 ? [action, form.slots[1]] : [form.slots[0], action]) as KeysForm['slots'];
    setForm({ ...form, slots });
    if (action) setCell(nextCell(slots, cells.length, active));
    setPicking(false);
    setNote(null);
  };

  // Press to pick: the next key pressed on the keyboard chooses what that key sends out of the box.
  const pressed = state.realtime?.triggered ? state.realtime.key : null;
  useEffect(() => {
    if (!picking || pressed === null) return;
    const key = profile.keys[0]?.[pressed];
    if (key) choose(key.factory);
    setPicking(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picking, pressed, profile]);

  // Actions outside the catalog (as stored in an older profile) are named by the keys that have them.
  const labelOf = (action: Action) =>
    groups.flatMap((g) => g.actions).find((a) => sameAction(a.action, action))?.label ??
    records.flatMap((r) => [[r.action, r.label] as const, [r.action2, r.label2] as const]).find(([a]) => sameAction(a, action))?.[1] ??
    action.join(' ');

  const run = async (sent: Promise<void>, done: string) => {
    try {
      await sent;
    } catch (e) {
      setNote({ text: e instanceof Error ? e.message : String(e), tone: 'warn' });
      return;
    }
    setNote({ text: `${done} on ${profile.names[layer]}. The keyboard picks it up within a second.`, tone: 'ok' });
  };

  const [first] = form.slots;
  const n = selected.length;
  const problem = modes && n ? formProblem(form, spec, modes, n) : null;
  const editable = n > 0 && !block && !legacy.length;

  const apply = () => {
    if (!spec || !isAction(first)) return;
    if (spec.mode === 0) return void run(session.assignAction(layer, selected, first), `${labelOf(first)} set on ${plural(n)}`);
    const second = form.slots[1];
    const values = {
      mode: spec.mode,
      action: first,
      action2: spec.action2 && isAction(second) ? second : null,
      count: form.count === MIXED ? 0 : form.count,
      time: form.time === MIXED ? 0 : form.time,
      jitter: spec.jitter && form.jitter === true,
    };
    void run(session.setKeyMode(layer, selected, values), `${spec.name} set on ${plural(n)}`);
  };

  const number = (field: 'count' | 'time', label: string, [min, max]: readonly [number, number], unit?: string) => {
    const value = form[field];
    return (
      <div className="number">
        <label htmlFor={`${id}-${field}`}>
          {label} <span className="faint">({min}–{max})</span>
        </label>
        <input
          id={`${id}-${field}`}
          type="number"
          min={min}
          max={max}
          className={value === MIXED ? 'mixed' : undefined}
          placeholder={value === MIXED ? 'Mixed' : undefined}
          value={value === MIXED || Number.isNaN(value) ? '' : value}
          onChange={(e) => (setForm({ ...form, [field]: e.target.valueAsNumber }), setNote(null))}
        />
        <span className="unit">{unit}</span>
      </div>
    );
  };

  const mixedModes = [...new Set(records.map((r) => r.modeName))].join(', ');
  const legacyKey = legacy.length === 1 ? profile.keys[layer]![legacy[0]!]! : null;

  return (
    <section className="panel">
      <Unavailable block={block}>
        {legacy.length > 0 && (
          <div className="notice">
            <p>
              {legacyKey ? (
                <>
                  <b>
                    {legacyKey.modeName}, sends {legacyKey.label} and {legacyKey.label2}.
                  </b>{' '}
                  Older profiles may have it. The app can show it but not edit it.
                </>
              ) : (
                `${legacy.length} of the selected keys have a mode the app can show but not edit (${[...new Set(legacy.map((k) => profile.keys[layer]![k]!.modeName))].join(', ')}).`
              )}{' '}
              Remove mode puts {legacyKey ? 'the key' : 'them'} back to {legacyKey ? 'its' : 'their'} default.
            </p>
            <button
              className="warn"
              onClick={() => void run(session.restoreKeys(layer, legacy), `Removed the mode from ${plural(legacy.length)}`)}
            >
              Remove mode
            </button>
          </div>
        )}
        {legacy.length < n || !n ? (
          <fieldset disabled={legacy.length > 0} className="form">
            <div className="stack">
              <label htmlFor={`${id}-mode`} className="caption">
                Mode
              </label>
              <select
                id={`${id}-mode`}
                className={form.mode === MIXED ? 'mixed' : undefined}
                value={form.mode === MIXED ? MIXED : form.mode}
                onChange={(e) => (setForm({ ...form, mode: Number(e.target.value) }), setCell(0), setNote(null))}
              >
                {form.mode === MIXED && (
                  <option value={MIXED} disabled>
                    Mixed: {mixedModes}
                  </option>
                )}
                {modes?.modes.map((m) => (
                  <option key={m.mode} value={m.mode}>
                    {m.name}
                  </option>
                ))}
              </select>
              {spec && <span className="caption">{MODE_HELP[spec.mode]}</span>}
            </div>

            <div className="cells">
              {cells.map((name, i) => {
                const value = form.slots[i]!;
                return (
                  <button
                    key={name}
                    className={`cell${value === MIXED ? ' mixed' : ''}`}
                    aria-pressed={active === i}
                    onClick={() => (setCell(i), setPicking(false))}
                  >
                    <span className="cell-name">
                      {name}
                      {active === i && ' · choosing below'}
                    </span>
                    <span className="cell-value">{value === MIXED ? 'Mixed' : value ? labelOf(value) : 'not chosen'}</span>
                  </button>
                );
              })}
            </div>

            {spec?.count && modes && number('count', spec.count, modes.count)}
            {spec?.time && modes && number('time', spec.time, modes.time, 'ms')}

            {spec && (
              <label className={`check${spec.jitter ? '' : ' faint'}`}>
                <input
                  type="checkbox"
                  ref={(el) => {
                    if (el) el.indeterminate = spec.jitter && form.jitter === MIXED;
                  }}
                  checked={spec.jitter && form.jitter === true}
                  disabled={!spec.jitter}
                  onChange={(e) => (setForm({ ...form, jitter: e.target.checked }), setNote(null))}
                />
                <span>
                  Random 1–5 ms delay
                  {!spec.jitter ? ' · not for this mode' : form.jitter === MIXED ? ' · mixed' : ''}
                </span>
              </label>
            )}

            <div className="catalog">
              <div className="catalog-head">
                <span className="fact">
                  Choose for <span className="accent">{cells[active]}</span>
                </span>
                <button
                  className="dashed"
                  aria-pressed={picking}
                  disabled={state.phase === 'disconnected'}
                  onClick={() => setPicking(!picking)}
                >
                  {picking ? 'Press a key on the keyboard…' : 'Pick by pressing a key'}
                </button>
              </div>
              <input
                type="search"
                className="search"
                placeholder="Search actions"
                aria-label="Search actions"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              <div className="chips" role="group" aria-label="Action groups">
                {groups.map((g) => (
                  <button
                    key={g.name}
                    aria-pressed={!query.trim() && group === g.name}
                    onClick={() => (setGroup(g.name), setQuery(''))}
                  >
                    {g.name}
                  </button>
                ))}
              </div>
              <div className="action-grid">
                {shownActions(groups, group, query).map(({ action, label }) => {
                  const on = isAction(form.slots[active]!) && sameAction(form.slots[active] as Action, action);
                  return (
                    <button key={action.join()} aria-pressed={on} onClick={() => choose(on ? null : action)}>
                      {label}
                    </button>
                  );
                })}
              </div>
              {query.trim() && !shownActions(groups, group, query).length && <p className="caption">No action matches.</p>}
            </div>
          </fieldset>
        ) : null}
      </Unavailable>
      <InspectorFooter result={note ?? (problem && editable ? { text: problem } : null)}>
        <button className="primary" disabled={!editable || !modes || problem !== null} onClick={apply}>
          {n ? `Apply to ${plural(n)}` : 'Apply to selected keys'}
        </button>
        <button
          disabled={!editable || form.mode === 0 || !isAction(first)}
          title={isAction(first) ? `Remove the mode: the keys send ${labelOf(first)}` : undefined}
          onClick={() =>
            isAction(first) &&
            (setForm({ ...form, mode: 0, slots: [first, null] }),
            void run(session.assignAction(layer, selected, first), `Plain key ${labelOf(first)} set on ${plural(n)}`))
          }
        >
          Plain key
        </button>
        <button
          disabled={!n || !!block}
          onClick={() => (setForm(BLANK), void run(session.restoreKeys(layer, selected), `Restored the default of ${plural(n)}`))}
        >
          Default
        </button>
      </InspectorFooter>
    </section>
  );
}
