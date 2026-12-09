import { describe, expect, it } from 'vitest';
import type { CalibrationView, KeyRecord, ModeInfo, ScreenUpload } from '../src/session/session';
import { calibrationLine, inspectorLine, keySentence, screenLine } from '../src/ui/describe';
import { KEYS } from '../src/ui/layout';
import { cellLabels, common, formOf, formProblem, MIXED, nextCell, shownActions } from '../src/ui/keys';
import { editBlock } from '../src/ui/status';

const key = (over: Partial<KeyRecord> = {}): KeyRecord => ({
  travel: 330,
  init: 0,
  press: 40,
  release: 40,
  mode: 0,
  action: [0, 0x29, 0xff],
  action2: [0, 0xff, 0xff],
  count: 10,
  time: 10,
  jitter: false,
  label: 'Esc',
  label2: 'Nothing',
  modeName: 'Press',
  modeTag: '',
  factory: [0, 0x39, 0xff],
  ...over,
});

const spec = (over: Partial<ModeInfo>): ModeInfo => ({
  mode: 0,
  name: 'Press',
  tag: '',
  action: 'Key',
  action2: null,
  count: null,
  time: null,
  jitter: false,
  ...over,
});
const press = spec({});
const shortLong = spec({ mode: 2, name: 'Short/Long', action: 'Tap', action2: 'Hold', time: 'Hold after' });
const nRapid = spec({ mode: 3, name: 'N Rapid fire', count: 'Taps', time: 'Every', jitter: true });
const ranges = { count: [1, 1000], time: [5, 5000] } as { count: [number, number]; time: [number, number] };

const ctrl: [number, number, number] = [0, 0xe0, 0xff];
const tapHold = key({ mode: 2, action2: ctrl, label2: 'Ctrl', time: 200, modeName: 'Short/Long' });

describe('mixed values', () => {
  it('keeps what all keys share and marks the rest Mixed', () => {
    expect(common([1, 1, 1])).toBe(1);
    expect(common([1, 2])).toBe(MIXED);
    const form = formOf([tapHold, { ...tapHold, time: 300 }]);
    expect(form.mode).toBe(2);
    expect(form.slots).toEqual([[0, 0x29, 0xff], ctrl]);
    expect(form.time).toBe(MIXED);
    expect(formOf([key(), tapHold]).mode).toBe(MIXED);
    expect(formOf([key(), key({ action: ctrl })]).slots[0]).toBe(MIXED);
    // A plain key has no second action, whatever its record holds.
    expect(formOf([key()]).slots[1]).toBeNull();
  });

  it('keeps Apply off until every Mixed field the mode uses is chosen', () => {
    expect(formProblem(formOf([key(), tapHold]), null, ranges, 2)).toMatch(/^Choose a mode to set it on all 2 keys/);
    const mixedTime = formOf([tapHold, { ...tapHold, time: 300 }]);
    expect(formProblem(mixedTime, shortLong, ranges, 2)).toBe('Enter Hold after to set it on all 2 keys.');
    expect(formProblem({ ...mixedTime, time: 250 }, shortLong, ranges, 2)).toBeNull();
    expect(formProblem({ ...mixedTime, time: 1 }, shortLong, ranges, 2)).toMatch(/5–5000/);
    const mixedAction = formOf([key(), key({ action: ctrl })]);
    expect(formProblem(mixedAction, press, ranges, 2)).toBe('Choose an action for “Key” to set it on all 2 keys.');
    expect(formProblem({ ...mixedAction, slots: [null, null] }, press, ranges, 2)).toBe('Choose what the keys send.');
    // Count and time a mode does not use may stay Mixed; the delay must be chosen where the mode takes it.
    const nrf = { ...formOf([key(), key({ count: 3, time: 50, jitter: true })]), mode: 3 };
    expect(formProblem({ ...nrf, count: 3, time: 50 }, nRapid, ranges, 2)).toMatch(/random delay/);
    expect(formProblem({ ...nrf, count: 3, time: 50, jitter: true }, nRapid, ranges, 2)).toBeNull();
    expect(formProblem({ ...nrf, count: 3, time: 50, jitter: true }, nRapid, ranges, 1)).toBeNull();
  });
});

describe('action cells', () => {
  it('names the cells by mode and moves to the next empty one', () => {
    expect(cellLabels(press)).toEqual(['Key']);
    expect(cellLabels(shortLong)).toEqual(['Tap', 'Hold']);
    expect(nextCell([ctrl, null], 2, 0)).toBe(1);
    expect(nextCell([null, ctrl], 2, 1)).toBe(0);
    expect(nextCell([ctrl, MIXED], 2, 0)).toBe(1);
    expect(nextCell([ctrl, ctrl], 2, 1)).toBe(1);
    expect(nextCell([ctrl, null], 1, 0)).toBe(0);
  });
});

describe('catalogue search', () => {
  const groups = [
    { name: 'Keys', actions: [{ action: [0, 4, 0xff] as [number, number, number], label: 'A' }, { action: [0, 0xe0, 0xff] as [number, number, number], label: 'Ctrl' }] },
    { name: 'Media', actions: [{ action: [2, 1, 0xff] as [number, number, number], label: 'Play/Pause' }] },
  ];
  it('shows the chosen group, or matches in every group while searching', () => {
    expect(shownActions(groups, 'Media', '').map((a) => a.label)).toEqual(['Play/Pause']);
    expect(shownActions(groups, 'Media', ' ctr ').map((a) => a.label)).toEqual(['Ctrl']);
    expect(shownActions(groups, 'Keys', 'a').map((a) => a.label)).toEqual(['A', 'Play/Pause']);
    expect(shownActions(groups, 'Nope', '')).toEqual([]);
  });
});

describe('inspector line', () => {
  it('says what the selection does now', () => {
    expect(keySentence(tapHold)).toBe('Taps send Esc, holding sends Ctrl.');
    expect(keySentence(key({ mode: 5, modeName: 'Cover' }))).toBe('Sends Esc, in a mode the app cannot edit.');
    expect(inspectorLine('keys', 0, [tapHold], null)).toBe('Taps send Esc, holding sends Ctrl.');
    expect(inspectorLine('keys', 0, [tapHold, key()], null)).toBe('These keys have different modes.');
    expect(inspectorLine('keys', 0, [key(), key({ label: 'A' })], null)).toBe('These keys send different actions.');
    expect(inspectorLine('keys', 0, [key(), key()], null)).toBe('Sends Esc.');
    expect(inspectorLine('keys', 0, [], null)).toMatch(/^Select keys/);
    expect(inspectorLine('actuation', 0, [key(), key()], null)).toBe('Actuation 0.40 mm, reset 0.40 mm.');
    expect(inspectorLine('actuation', 0, [key({ init: 10 })], null)).toBe('Initial 0.10 mm, actuation 0.40 mm, reset 0.40 mm.');
    expect(inspectorLine('actuation', 0, [key(), key({ press: 20 })], null)).toBe('These keys have different actuation.');
    expect(inspectorLine('socd', 3, [], null)).toBe('SOCD pairs work on layers 1–3 only.');
    expect(inspectorLine('lighting', 0, [], Uint8Array.of(0x12, 0, 0, 0, 0))).toBe('Static backlight, light bar static.');
    expect(inspectorLine('lighting', 0, [], null)).toMatch(/while it syncs/);
    expect(inspectorLine('screen', 0, [], null)).toBe('');
  });

  it('says where calibration and the screen stand', () => {
    const cal = (status: number, measured = false): CalibrationView => ({ status, rest: 1800, bottom: 2000, measured });
    const table: (CalibrationView | null)[] = [];
    KEYS.forEach((k, i) => (table[k.index] = i < 2 ? cal(1, true) : i < 12 ? cal(2, true) : cal(2)));
    const line = (over: Partial<Parameters<typeof calibrationLine>[0]>) =>
      calibrationLine({ phase: 'active', calibration: table, calibrating: false, ...over });
    expect(line({ calibrating: true })).toBe('Calibrating: 10 done, 2 failed.');
    expect(line({})).toBe(`${KEYS.length - 2} of ${KEYS.length} keys calibrated, 2 with an error.`);
    expect(line({ calibration: table.map((e) => e && cal(2)) })).toBe(`${KEYS.length} of ${KEYS.length} keys calibrated.`);
    expect(line({ calibration: [] })).toBe('Waiting for the keyboard…');
    expect(line({ phase: 'disconnected', calibration: [] })).toBe('Not connected.');

    const upload: ScreenUpload = { state: 'sending', sent: 43, total: 100, idleSecs: 0, error: null };
    const gif = { name: 'cat.gif', frames: 64 };
    expect(screenLine(null, null)).toBe('No image chosen.');
    expect(screenLine(null, gif)).toBe('Ready to upload: cat.gif, 64 frames.');
    expect(screenLine(null, { name: 'a.png', frames: 1 })).toBe('Ready to upload: a.png, a still image.');
    expect(screenLine(upload, gif)).toBe('Uploading 43%.');
    expect(screenLine({ ...upload, state: 'waiting' }, gif)).toMatch(/erasing/);
    expect(screenLine({ ...upload, state: 'done' }, null)).toBe('No image chosen.');
  });
});

describe('editBlock', () => {
  it('says why edits are refused and whether pairing is the way out', () => {
    expect(editBlock({ phase: 'active', attention: null, pendingImport: null })).toBeNull();
    expect(editBlock({ phase: 'active', attention: null, pendingImport: 'a.hmc' })).toEqual({
      text: 'Confirm or discard the imported profile first.',
      pairing: true,
    });
    expect(editBlock({ phase: 'listening', attention: { kind: 'not-paired' }, pendingImport: null })).toEqual({
      text: 'Changes need syncing. Not paired yet: confirm a profile to start syncing.',
      pairing: true,
    });
    expect(editBlock({ phase: 'listening', attention: { kind: 'halted' }, pendingImport: null })?.pairing).toBe(false);
    expect(editBlock({ phase: 'listening', attention: null, pendingImport: null })?.pairing).toBe(false);
    expect(editBlock({ phase: 'disconnected', attention: null, pendingImport: null })?.text).toMatch(/not connected/);
  });
});
