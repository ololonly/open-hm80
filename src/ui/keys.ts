import type { ActionGroup, KeyRecord, ModeInfo, Modes } from '../session/session';
import { modeProblem, sameAction } from './format';

/** A field whose selected keys disagree: shown as "Mixed", never sent until the user chooses a value. */
export const MIXED = 'mixed';
export type Mixed = typeof MIXED;

type Action = readonly number[];

/** What the Keys form holds for the selected keys. A null action is one not chosen yet. */
export interface KeysForm {
  mode: number | Mixed;
  slots: readonly [Action | null | Mixed, Action | null | Mixed];
  count: number | Mixed;
  time: number | Mixed;
  jitter: boolean | Mixed;
}

/** The one value all of `values` share, or {@link MIXED}. */
export function common<T>(values: readonly T[], same: (a: T, b: T) => boolean = Object.is): T | Mixed {
  const [first] = values;
  return values.every((v) => same(v, first!)) ? first! : MIXED;
}

/** The form for these keys (at least one): each field the keys share, the rest Mixed. A plain key has no second action. */
export function formOf(keys: readonly KeyRecord[]): KeysForm {
  return {
    mode: common(keys.map((k) => k.mode)),
    slots: [
      common<Action>(keys.map((k) => k.action), sameAction),
      common<Action | null>(keys.map((k) => (k.mode === 0 ? null : k.action2)), (a, b) => (a && b ? sameAction(a, b) : a === b)),
    ],
    count: common(keys.map((k) => k.count)),
    time: common(keys.map((k) => k.time)),
    jitter: common(keys.map((k) => k.jitter)),
  };
}

/** One line on what a mode does, under the mode select. */
export const MODE_HELP: Readonly<Record<number, string>> = {
  0: 'The key sends one action.',
  1: 'Sends the key on press and another action when you let go.',
  2: 'A short tap sends one action, holding sends another.',
  3: 'One press taps the action a set number of times.',
  4: 'While held, the action is tapped again and again.',
  6: 'A slow press sends one action, a fast press another.',
};

/** The action cells a mode has, by what the form calls them: "Key", or "Tap" and "Hold", and so on. */
export const cellLabels = (spec: Pick<ModeInfo, 'action' | 'action2'>): string[] =>
  spec.action2 ? [spec.action, spec.action2] : [spec.action];

/** The cell to fill after one was chosen: the next empty or Mixed one after it, else the same. */
export function nextCell(slots: KeysForm['slots'], cells: number, chosen: number): number {
  for (let step = 1; step < cells; step++) {
    const i = (chosen + step) % cells;
    if (slots[i] === null || slots[i] === MIXED) return i;
  }
  return chosen;
}

/**
 * Why the form cannot be applied to `n` keys yet, or null if it can: a Mixed field the mode uses, an action not
 * chosen, or a value out of range. The core checks again.
 */
export function formProblem(form: KeysForm, spec: ModeInfo | null, ranges: Pick<Modes, 'count' | 'time'>, n: number): string | null {
  const all = n === 1 ? 'the key' : `all ${n} keys`;
  if (form.mode === MIXED || !spec) return `Choose a mode to set it on ${all}. Nothing changes until you apply.`;
  const names = cellLabels(spec);
  for (const [i, name] of names.entries()) {
    if (form.slots[i] === MIXED) return `Choose an action for “${name}” to set it on ${all}.`;
  }
  if (spec.mode === 0) return form.slots[0] ? null : 'Choose what the keys send.';
  if (spec.count && form.count === MIXED) return `Enter ${spec.count} to set it on ${all}.`;
  if (spec.time && form.time === MIXED) return `Enter ${spec.time} to set it on ${all}.`;
  if (spec.jitter && form.jitter === MIXED) return `Tick or clear the random delay to set it on ${all}.`;
  const slots = form.slots as readonly (Action | null)[];
  return modeProblem(spec, slots, form.count as number, form.time as number, ranges);
}

/**
 * The actions to show: matches of `query` in every group while searching, else the chosen group's. Matching ignores
 * case and spaces at the ends.
 */
export function shownActions(groups: readonly ActionGroup[], group: string, query: string): ActionGroup['actions'] {
  const q = query.trim().toLowerCase();
  if (q) return groups.flatMap((g) => g.actions.filter((a) => a.label.toLowerCase().includes(q)));
  return groups.find((g) => g.name === group)?.actions ?? [];
}
