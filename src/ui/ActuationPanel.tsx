import { useEffect, useId, useState } from 'react';
import { ACTUATION_PRESETS } from '../protocol/constants';
import { KEY_LABELS } from '../protocol/layout';
import { actuationProblem, type ActuationValues, type Profile } from '../protocol/profile';
import { desktop, session } from '../session/useSession';
import { mm } from './format';

interface Props {
  profile: Profile;
  layer: number;
  selected: readonly number[];
  syncing: boolean;
}

const FIELDS = [
  { field: 'init', label: 'Initial actuation', min: 0, hint: 'Dead zone at the top of the stroke.' },
  { field: 'press', label: 'Actuation', min: 1, hint: 'Travel down that triggers the key.' },
  { field: 'release', label: 'Reset', min: 1, hint: 'Travel up that releases it.' },
] as const;

const read = (profile: Profile, layer: number, key: number): ActuationValues => ({
  init: profile.get(layer, key, 'init'),
  press: profile.get(layer, key, 'press'),
  release: profile.get(layer, key, 'release'),
});

/** Actuation point and rapid trigger distances for the selected keys on the layer shown. */
export function ActuationPanel({ profile, layer, selected, syncing }: Props) {
  const id = useId();
  const first = selected[0];
  const [values, setValues] = useState<ActuationValues>({ init: 0, press: 200, release: 200 });
  const [applied, setApplied] = useState<string | null>(null);

  // Selecting keys loads the form from the first of them.
  useEffect(() => {
    if (first !== undefined) setValues(read(profile, layer, first));
    setApplied(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first, layer]);

  const keys = selected.length ? selected : [...KEY_LABELS.keys()];
  const travel = Math.min(...keys.map((k) => profile.get(0, k, 'travel')));
  const maxTravel = Math.max(...[...KEY_LABELS.keys()].map((k) => profile.get(0, k, 'travel')));
  const problem = actuationProblem(values, travel);
  const pending = selected.some((k) => {
    const v = read(profile, layer, k);
    return v.init !== values.init || v.press !== values.press || v.release !== values.release;
  });

  const apply = async () => {
    try {
      await session.setActuation(layer, selected, values);
    } catch (e) {
      setApplied(e instanceof Error ? e.message : String(e));
      return;
    }
    const sensitive = values.press < 20 || values.release < 20 ? ' Values under 0.20 mm are very sensitive and may chatter.' : '';
    setApplied(
      `Applied to ${selected.length} key${selected.length === 1 ? '' : 's'} on ${profile.name(layer)}. ` +
        (syncing ? 'The keyboard picks it up within a second.' : 'It is sent when you start syncing.') +
        sensitive,
    );
  };

  const how = (
    <p>
      A key triggers once it is pressed past the initial actuation plus the actuation distance. After that it works as
      a rapid trigger: it triggers again each time it goes down by the actuation distance and releases when it comes up
      by the reset distance.
    </p>
  );

  return (
    <section className="panel">
      <h2>Actuation</h2>
      {desktop ? (
        <details className="how">
          <summary>How it works</summary>
          {how}
        </details>
      ) : (
        how
      )}
      {FIELDS.map(({ field, label, min, hint }) => (
        <div className="field" key={field}>
          <label htmlFor={`${id}-${field}`}>{label}</label>
          <input
            id={`${id}-${field}`}
            type="range"
            min={min}
            max={maxTravel}
            value={values[field]}
            title={hint}
            onChange={(e) => {
              setValues({ ...values, [field]: Number(e.target.value) });
              setApplied(null);
            }}
          />
          <output htmlFor={`${id}-${field}`}>{mm(values[field])} mm</output>
        </div>
      ))}
      <div className="row">
        {ACTUATION_PRESETS.map(({ name, ...preset }) => (
          <button key={name} onClick={() => (setValues(preset), setApplied(null))}>
            {name} <span className="dim">{mm(preset.init)} / {mm(preset.press)} / {mm(preset.release)}</span>
          </button>
        ))}
      </div>
      <div className="row">
        <button className="primary" disabled={!selected.length || problem !== null || !pending} onClick={() => void apply()}>
          {selected.length ? `Apply to ${selected.length} selected key${selected.length === 1 ? '' : 's'}` : 'Apply to selected keys'}
        </button>
      </div>
      <p className={`note${problem ? ' warn' : ''}`}>
        {problem ??
          applied ??
          (!selected.length
            ? 'Select keys on the keyboard above. Shift-click adds to the selection.'
            : pending
              ? 'Not applied yet. The keyboard keeps its current values until you apply.'
              : 'The selected keys already have these values.')}
      </p>
    </section>
  );
}
