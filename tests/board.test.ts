import { describe, expect, it } from 'vitest';
import type { KeyRecord, ProfileView } from '../src/session/session';
import {
  calibrationCounts,
  fitLabel,
  heatColor,
  keyFace,
  modeTag,
  pairOf,
  usualDepth,
  type BoardInput,
} from '../src/ui/board';
import { KEYS } from '../src/ui/layout';

const record = (over: Partial<KeyRecord> = {}): KeyRecord => ({
  travel: 330,
  init: 0,
  press: 200,
  release: 200,
  mode: 0,
  action: [0, 4, 0xff],
  action2: [0, 0xff, 0xff],
  count: 0,
  time: 0,
  jitter: false,
  label: 'A',
  label2: '',
  modeName: 'Press',
  modeTag: '',
  factory: [0, 4, 0xff],
  ...over,
});

/** One layer where every key is a plain A at 2.00 mm, with some keys overridden. */
const profile = (over: Record<number, Partial<KeyRecord>> = {}): ProfileView => ({
  names: ['Layer 1'],
  keys: [Array.from({ length: 84 }, (_, i) => record(over[i]))],
});

const input = (section: BoardInput['section'], p: ProfileView | null, more: Partial<BoardInput> = {}): BoardInput => ({
  section,
  profile: p,
  layer: 0,
  selected: new Set(),
  socd: null,
  calibration: [],
  calibrating: false,
  ...more,
});

const W = { index: 32, label: 'W' };

describe('actuation', () => {
  it('shows mm on every key and colours only the keys off the usual depth', () => {
    const p = profile({ 32: { press: 40 } });
    const usual = usualDepth(p, 0);
    expect(usual).toBe(200);
    const w = keyFace(input('actuation', p), W, 40, usual);
    expect(w.value).toBe('0.40');
    expect(w.heat).not.toBeNull();
    const a = keyFace(input('actuation', p), { index: 47, label: 'A' }, 40, usual);
    expect([a.value, a.heat]).toEqual(['2.00', null]);
    expect(a.aria).toBe(', actuates at 2.00 millimetres');
  });

  it('colours shallow keys dark with light text and deep ones pale', () => {
    expect(heatColor(10)).toEqual({ fill: '#2f6fe0', light: true });
    expect(heatColor(120)).toEqual({ fill: '#6d9cf0', light: false });
    expect(heatColor(500).fill).toBe('#eef3fc');
  });
});

describe('keys', () => {
  it('names what a key sends when it is not its own action, with the dot and the mode tag', () => {
    const p = profile({ 32: { action: [3, 2, 0xff], label: 'Vol+' }, 46: { mode: 2, modeTag: 'S/L', modeName: 'Short/Long' } });
    const w = keyFace(input('keys', p), W, 40, 200);
    expect([w.legend, w.mark, w.value]).toEqual(['Vol+', true, '']);
    expect(w.aria).toBe(', sends Vol+, changed');
    // A remap shows in every section, not only in Keys.
    const other = keyFace(input('actuation', p), W, 40, 200);
    expect([other.legend, other.mark, other.tag]).toEqual(['Vol+', true, '']);
    const caps = keyFace(input('keys', p), { index: 46, label: 'Caps' }, 40, 200);
    expect([caps.legend, caps.tag, caps.aria]).toEqual(['Caps', 'S/L', ', Short/Long']);
  });

  it('dashes a key that does nothing', () => {
    const p = profile({ 32: { action: [0, 0xff, 0xff], label: 'Nothing' } });
    expect(keyFace(input('keys', p), W, 40, 200).classes).toContain('nothing');
  });

  it('shows the real count of N Rapid fire', () => {
    expect(modeTag({ modeTag: 'NRF', count: 3 })).toBe('N×3');
    expect(modeTag({ modeTag: 'RF', count: 3 })).toBe('RF');
    expect(modeTag({ modeTag: '', count: 0 })).toBe('');
  });

  it('fits long names without squeezing them', () => {
    expect(fitLabel('Vol+', 40)).toEqual({ text: 'Vol+', small: false });
    expect(fitLabel('Speed+', 40)).toEqual({ text: 'Speed+', small: true });
    expect(fitLabel('Backspace', 35)).toEqual({ text: 'Backs…', small: true });
  });
});

describe('socd', () => {
  const socd: BoardInput['socd'] = [[47, 49], [32, 48]];
  it('badges the keys of each pair with its number', () => {
    expect([47, 49, 32, 48, 50].map((k) => pairOf(socd, k))).toEqual([0, 0, 1, 1, -1]);
    expect(pairOf(null, 47)).toBe(-1);
    const face = keyFace(input('socd', profile(), { socd }), W, 40, 200);
    expect(face.badge).toEqual({ text: '2', tone: 'pair2' });
    expect(face.aria).toBe(', pair 2');
    expect(keyFace(input('socd', profile(), { socd: [null, null] }), W, 40, 200).badge).toBeNull();
  });
});

describe('calibration', () => {
  const entry = (status: number, measured = false) => ({ status, rest: 1, bottom: 2, measured });
  it('marks each key by its stored status, neutral until the table arrives', () => {
    const table = [entry(2), entry(1), entry(0)];
    const f = (i: number, calibration: BoardInput['calibration']) =>
      keyFace(input('calibration', null, { calibration }), { index: i, label: 'x' }, 40, 0);
    expect(f(0, table).classes).toEqual(['cal-ok']);
    expect([f(1, table).classes, f(1, table).badge?.text]).toEqual([['cal-failed'], '!']);
    expect(f(2, table).aria).toBe(', never calibrated');
    expect([f(0, []).classes, f(0, []).aria]).toEqual([['cal-none'], '']);
  });

  it('counts the statuses, or this run while calibrating', () => {
    const table = KEYS.map((k) => (k.index < 80 ? entry(2, k.index < 10) : entry(1, k.index === 80)));
    expect(calibrationCounts(table, false)).toMatchObject({ ok: 80, failed: 4, never: 0 });
    expect(calibrationCounts(table, true)).toMatchObject({ measured: 10, failed: 1, waiting: 73 });
  });
});

describe('screen and lighting', () => {
  it('dims the keys for the screen and adds nothing for lighting', () => {
    expect(keyFace(input('screen', profile()), W, 40, 200).classes).toEqual(['faded']);
    const l = keyFace(input('lighting', profile()), W, 40, 200);
    expect([l.legend, l.value, l.tag, l.badge, l.mark, l.aria]).toEqual(['W', '', '', null, false, '']);
  });
});
