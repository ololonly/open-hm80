import { useEffect, useId, useState } from 'react';
import type { ProfileView } from '../session/session';
import { session } from '../session/useSession';
import { ACTUATION_PRESETS } from './constants';
import { actuationProblem, mm, type ActuationValues } from './format';
import { InspectorFooter, Unavailable, type Result } from './Inspector';
import { KEY_LABELS } from './layout';
import type { EditBlock } from './status';

interface Props {
  profile: ProfileView;
  layer: number;
  selected: readonly number[];
  block: EditBlock | null;
}

const FIELDS = [
  { field: 'init', label: 'Initial actuation', min: 0, hint: 'Dead zone at the top of the stroke.' },
  { field: 'press', label: 'Actuation', min: 1, hint: 'Travel down that triggers the key.' },
  { field: 'release', label: 'Reset', min: 1, hint: 'Travel up that releases it.' },
] as const;

const read = (profile: ProfileView, layer: number, key: number): ActuationValues => {
  const { init, press, release } = profile.keys[layer]![key]!;
  return { init, press, release };
};

/** Actuation point and rapid trigger distances for the selected keys on the layer shown. */
export function ActuationPanel({ profile, layer, selected, block }: Props) {
  const id = useId();
  const first = selected[0];
  const [values, setValues] = useState<ActuationValues>({ init: 0, press: 200, release: 200 });
  const [applied, setApplied] = useState<Result | null>(null);

  // Selecting keys loads the form from the first of them.
  useEffect(() => {
    if (first !== undefined) setValues(read(profile, layer, first));
    setApplied(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first, layer]);

  const keys = selected.length ? selected : [...KEY_LABELS.keys()];
  const travel = Math.min(...keys.map((k) => profile.keys[0]![k]!.travel));
  const maxTravel = Math.max(...[...KEY_LABELS.keys()].map((k) => profile.keys[0]![k]!.travel));
  const problem = actuationProblem(values, travel);
  const pending = selected.some((k) => {
    const v = read(profile, layer, k);
    return v.init !== values.init || v.press !== values.press || v.release !== values.release;
  });

  const apply = async () => {
    try {
      await session.setActuation(layer, selected, values);
    } catch (e) {
      setApplied({ text: e instanceof Error ? e.message : String(e), tone: 'warn' });
      return;
    }
    const sensitive = values.press < 20 || values.release < 20 ? ' Values under 0.20 mm are very sensitive and may chatter.' : '';
    setApplied({
      text:
        `Applied to ${selected.length} key${selected.length === 1 ? '' : 's'} on ${profile.names[layer]}. ` +
        'The keyboard picks it up within a second.' +
        sensitive,
      tone: 'ok',
    });
  };

  return (
    <section className="panel">
      <Unavailable block={block}>
        <details className="how">
          <summary>How it works</summary>
          <p>
            A key triggers once it is pressed past the initial actuation plus the actuation distance. After that it works
            as a rapid trigger: it triggers again each time it goes down by the actuation distance and releases when it
            comes up by the reset distance.
          </p>
        </details>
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
      </Unavailable>
      <InspectorFooter
        result={
          block
            ? null
            : problem
              ? { text: problem, tone: 'warn' }
              : (applied ?? {
                  text: !selected.length
                    ? 'Select keys on the keyboard. Shift-click adds to the selection.'
                    : pending
                      ? 'Not applied yet. The keyboard keeps its current values until you apply.'
                      : 'The selected keys already have these values.',
                })
        }
      >
        <button
          className="primary"
          disabled={!selected.length || !!block || problem !== null || !pending}
          onClick={() => void apply()}
        >
          {selected.length ? `Apply to ${selected.length} key${selected.length === 1 ? '' : 's'}` : 'Apply to selected keys'}
        </button>
      </InspectorFooter>
    </section>
  );
}
