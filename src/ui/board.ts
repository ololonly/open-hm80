import type { CalibrationView, KeyRecord, ProfileView } from '../session/session';
import { calibrationKind, doesNothing, isRemapped, mm, sameAction, type CalibrationKind } from './format';
import type { Section } from './Header';
import { KEYS } from './layout';

/** What the board draws over a key besides its label, selection and live travel; depends on the section. */
export interface KeyFace {
  legend: string;
  /** Long legends use the smaller label size. */
  small: boolean;
  /** Bottom-right number (millimetres), or ''. */
  value: string;
  /** Bottom-left mode tag, or ''. */
  tag: string;
  /** Top-right badge: an SOCD pair or a calibration error. */
  badge: { text: string; tone: 'pair1' | 'pair2' | 'error' } | null;
  /** The blue dot: the key sends something else than out of the box on this layer. */
  mark: boolean;
  /** Actuation heat colour, or null for the key's own colour. */
  heat: { fill: string; light: boolean } | null;
  /** Extra classes on the key (`nothing`, `cal-*`, `faded`). */
  classes: string[];
  /** What the overlay says, appended to the key's name in its aria-label. */
  aria: string;
}

export interface BoardInput {
  section: Section;
  profile: ProfileView | null;
  layer: number;
  selected: ReadonlySet<number>;
  /** The SOCD pairs of the layer shown, or null if it has none. */
  socd: readonly ([number, number] | null)[] | null;
  calibration: readonly (CalibrationView | null)[];
  calibrating: boolean;
}

/** Where a key actuates, in 0.01 mm. */
const depthOf = (r: KeyRecord): number => r.init + r.press;

/** The most common actuation depth on a layer (the smaller one on a tie), in 0.01 mm. */
export function usualDepth(profile: ProfileView, layer: number): number {
  const counts = new Map<number, number>();
  for (const k of KEYS) {
    const d = depthOf(profile.keys[layer]![k.index]!);
    counts.set(d, (counts.get(d) ?? 0) + 1);
  }
  let best = 0;
  let most = 0;
  for (const [d, n] of counts) if (n > most || (n === most && d < best)) [best, most] = [d, n];
  return best;
}

/** Heat scale stops: actuation depth in mm, colour. Shallow is a strong blue, deep fades to near white. */
export const HEAT_STOPS: readonly (readonly [number, string])[] = [
  [0.1, '#2f6fe0'],
  [1.2, '#6d9cf0'],
  [1.6, '#b8cdf2'],
  [3.3, '#eef3fc'],
];

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** The heat colour of a depth in 0.01 mm, and whether it is dark enough for light text. */
export function heatColor(hundredths: number): { fill: string; light: boolean } {
  const at = Math.min(Math.max(hundredths / 100, HEAT_STOPS[0]![0]), HEAT_STOPS[HEAT_STOPS.length - 1]![0]);
  const i = Math.max(1, HEAT_STOPS.findIndex(([d]) => d >= at));
  const [d0, c0] = HEAT_STOPS[i - 1]!;
  const [d1, c1] = HEAT_STOPS[i]!;
  const t = (at - d0) / (d1 - d0);
  const [a, b] = [rgb(c0), rgb(c1)];
  const fill = `#${a.map((v, j) => Math.round(v + (b[j]! - v) * t).toString(16).padStart(2, '0')).join('')}`;
  return { fill, light: at < 0.8 };
}

/** The CSS gradient of the heat scale from its first to its last stop, for the legend. */
export const heatGradient = (): string => {
  const [lo, hi] = [HEAT_STOPS[0]![0], HEAT_STOPS[HEAT_STOPS.length - 1]![0]];
  return `linear-gradient(to right, ${HEAT_STOPS.map(([d, c]) => `${c} ${(((d - lo) / (hi - lo)) * 100).toFixed(1)}%`).join(', ')})`;
};

/** The board's tag for a key mode: N Rapid fire shows its real count. */
export const modeTag = (r: Pick<KeyRecord, 'modeTag' | 'count'>): string =>
  r.modeTag === 'NRF' ? `N×${r.count}` : r.modeTag;

/** Index (0 or 1) of the SOCD pair a key is in, or -1. */
export const pairOf = (socd: BoardInput['socd'], key: number): number =>
  socd?.findIndex((keys) => keys?.includes(key)) ?? -1;

/**
 * A legend that fits `room` pixels: at the normal size (about 7 px a character), else at the small size (about
 * 5.2 px), else cut with an ellipsis. The full name stays in the aria-label.
 */
export function fitLabel(label: string, room: number): { text: string; small: boolean } {
  const chars = [...label];
  if (chars.length * 7 <= room) return { text: label, small: false };
  const max = Math.floor(room / 5.2);
  return { text: chars.length <= max ? label : `${chars.slice(0, Math.max(1, max - 1)).join('')}…`, small: true };
}

const CAL_ARIA: Record<CalibrationKind, string> = {
  ok: ', calibrated',
  failed: ', calibration error',
  never: ', never calibrated',
  unknown: ', calibration status unknown',
  none: '',
  measured: ', measured in this run',
  waiting: ', not measured in this run',
};

/** How many keys are in each calibration state (while calibrating, by this run). */
export function calibrationCounts(
  table: readonly (CalibrationView | null)[],
  calibrating: boolean,
): Record<CalibrationKind, number> {
  const counts = { ok: 0, failed: 0, never: 0, unknown: 0, none: 0, measured: 0, waiting: 0 };
  for (const k of KEYS) counts[calibrationKind(table[k.index], calibrating)]++;
  return counts;
}

/**
 * What one key shows in a section. Actuation: the heat colour and the mm value of keys off the layer's usual depth
 * (and of selected keys). Keys: what it sends if not its own action, the dot, the mode tag, a dashed cap for Nothing.
 * SOCD: the pair badge. Calibration: the stored status, or this run's. Screen: dimmed. Lighting: nothing extra.
 */
export function keyFace(input: BoardInput, key: { index: number; label: string }, room: number, usual: number): KeyFace {
  const { section, profile, layer } = input;
  const face: KeyFace = { legend: key.label, small: false, value: '', tag: '', badge: null, mark: false, heat: null, classes: [], aria: '' };
  const record = profile?.keys[layer]![key.index];
  if (section === 'actuation' && record) {
    const depth = depthOf(record);
    face.aria = `, actuates at ${mm(depth)} millimetres`;
    if (depth !== usual) face.heat = heatColor(depth);
    if (depth !== usual || input.selected.has(key.index)) face.value = mm(depth);
  } else if (section === 'keys' && record) {
    // A key's own action is what it sends out of the box on the first layer.
    const named = !sameAction(record.action, profile.keys[0]![key.index]!.factory);
    face.mark = isRemapped(record);
    face.tag = modeTag(record);
    if (named) {
      face.legend = record.label;
      face.aria += `, sends ${record.label}`;
      if (doesNothing(record.action)) face.classes.push('nothing');
    }
    if (face.mark) face.aria += ', changed';
    if (face.tag) face.aria += `, ${record.modeName}${record.modeTag === 'NRF' ? ` ${record.count} taps` : ''}`;
  } else if (section === 'socd') {
    const pair = pairOf(input.socd, key.index);
    if (pair >= 0) {
      face.badge = { text: String(pair + 1), tone: pair === 0 ? 'pair1' : 'pair2' };
      face.aria = `, pair ${pair + 1}`;
    }
  } else if (section === 'calibration') {
    const kind = calibrationKind(input.calibration[key.index], input.calibrating);
    face.classes.push(`cal-${kind}`);
    if (kind === 'failed') face.badge = { text: '!', tone: 'error' };
    face.aria = CAL_ARIA[kind];
  } else if (section === 'screen') {
    face.classes.push('faded');
  }
  const fit = fitLabel(face.legend, room);
  face.legend = fit.text;
  face.small = fit.small;
  return face;
}
