import { describe, expect, it } from 'vitest';
import {
  actuationProblem,
  calibrationKind,
  doesNothing,
  fitScreen,
  formatDuration,
  isRemapped,
  modeProblem,
  screenSizes,
  uploadEstimate,
  uploadTiming,
} from '../src/ui/format';

describe('actuationProblem', () => {
  it('applies the reference limits', () => {
    expect(actuationProblem({ init: 0, press: 200, release: 200 }, 330)).toBeNull();
    expect(actuationProblem({ init: 10, press: 2, release: 4 }, 330)).toBeNull();
    expect(actuationProblem({ init: 0, press: 5, release: 5 }, 330)).toMatch(/at least/);
    expect(actuationProblem({ init: 200, press: 200, release: 10 }, 330)).toMatch(/deeper/);
    expect(actuationProblem({ init: 0, press: 100, release: 400 }, 330)).toMatch(/Reset/);
  });
});

describe('key assignments', () => {
  it('tells a remapped key from its default', () => {
    expect(isRemapped({ action: [0, 0x45, 0xff], factory: [0, 0x45, 0xff] })).toBe(false);
    expect(isRemapped({ action: [2, 2, 0xff], factory: [0, 0x45, 0xff] })).toBe(true);
    expect(doesNothing([0, 0xff, 0xff])).toBe(true);
    expect(doesNothing([0, 0x04, 0xff])).toBe(false);
  });
});

describe('modeProblem', () => {
  const ranges = { count: [1, 1000] as [number, number], time: [5, 5000] as [number, number] };
  const tapHold = { mode: 2, name: 'Short/Long', tag: 'S/L', action: 'Tap', action2: 'Hold', count: null, time: 'Hold after', jitter: false };
  const nRapid = { mode: 3, name: 'N Rapid fire', tag: 'NRF', action: 'Key', action2: null, count: 'Taps', time: 'Every', jitter: true };
  const a = [0, 4, 0xff];

  it('needs every action the mode sends', () => {
    expect(modeProblem(tapHold, [a, [0, 5, 0xff]], 0, 200, ranges)).toBeNull();
    expect(modeProblem(tapHold, [a, null], 0, 200, ranges)).toMatch(/Hold/);
    expect(modeProblem(tapHold, [[0, 0xff, 0xff], a], 0, 200, ranges)).toMatch(/Tap/);
    expect(modeProblem(nRapid, [a, null], 5, 50, ranges)).toBeNull();
  });

  it('checks count and time only where the mode uses them', () => {
    expect(modeProblem(tapHold, [a, a], 0, 4, ranges)).toMatch(/Hold after must be 5–5000 ms/);
    expect(modeProblem(nRapid, [a, null], 1001, 50, ranges)).toMatch(/Taps must be 1–1000/);
    expect(modeProblem(nRapid, [a, null], 2.5, 50, ranges)).toMatch(/Taps/);
    expect(modeProblem(nRapid, [a, null], 1000, 5000, ranges)).toBeNull();
  });
});

describe('calibrationKind', () => {
  const entry = (status: number, measured: boolean) => ({ status, rest: 1, bottom: 2, measured });
  it('reads the stored status', () => {
    expect([2, 1, 0, 7].map((s) => calibrationKind(entry(s, false)))).toEqual(['ok', 'failed', 'never', 'unknown']);
    expect(calibrationKind(null)).toBe('none');
  });
  it('while calibrating, counts only this run', () => {
    expect(calibrationKind(entry(2, false), true)).toBe('waiting');
    expect(calibrationKind(null, true)).toBe('waiting');
    expect(calibrationKind(entry(2, true), true)).toBe('measured');
    expect(calibrationKind(entry(1, true), true)).toBe('failed');
    expect(calibrationKind(entry(0, true), true)).toBe('failed');
  });
});

describe('fitScreen', () => {
  it('keeps images that fit and scales larger ones down like QSize::scaled', () => {
    expect(fitScreen(16, 16, 240, 135)).toEqual([16, 16]);
    expect(fitScreen(240, 135, 240, 135)).toEqual([240, 135]);
    expect(fitScreen(480, 270, 240, 135)).toEqual([240, 135]);
    expect(fitScreen(1000, 1000, 240, 135)).toEqual([135, 135]);
    expect(fitScreen(1920, 1000, 240, 135)).toEqual([240, 125]);
    expect(fitScreen(100, 200, 240, 135)).toEqual([67, 135]);
    expect(fitScreen(100000, 1, 240, 135)).toEqual([240, 1]);
  });
});

describe('screenSizes', () => {
  it('pads like the reference and announces a GIF at 3 bytes a pixel', () => {
    expect(screenSizes(2, 2, 1, 'bmp')).toEqual({ file: 256, announced: 256 });
    expect(screenSizes(10, 10, 3, 'gif')).toEqual({ file: 768, announced: 1024 });
    expect(screenSizes(240, 135, 1, 'png')).toEqual({ file: 97280, announced: 97280 });
    expect(screenSizes(240, 135, 120, 'gif')).toEqual({ file: 7776256, announced: 11664128 });
  });
});

describe('uploadEstimate', () => {
  it('uses the reference rates', () => {
    const { erase, transfer } = uploadEstimate(screenSizes(240, 135, 120, 'gif'));
    expect(Math.round(erase)).toBe(14);
    expect(Math.round(transfer)).toBe(518);
    expect(formatDuration(transfer)).toBe('8 min 38 s');
    expect(formatDuration(45.4)).toBe('45 s');
    expect(formatDuration(120)).toBe('2 min');
  });
});

describe('uploadTiming', () => {
  it('says the elapsed time and when the keyboard last asked', () => {
    expect(uploadTiming(65, 2)).toBe('Elapsed 1 min 5 s · the keyboard asked for data 2 s ago');
    expect(uploadTiming(3, 0)).toBe('Elapsed 3 s · the keyboard asked for data just now');
    expect(uploadTiming(null, 12)).toBe('The keyboard asked for data 12 s ago');
    expect(uploadTiming(7.4, null)).toBe('Elapsed 7 s');
    expect(uploadTiming(null, null)).toBe('');
  });
});
