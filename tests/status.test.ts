import { describe, expect, it } from 'vitest';
import type { SessionState } from '../src/session/session';
import { calibrationLost, headerStatus, layerNote } from '../src/ui/status';

const base = {
  phase: 'active',
  busy: false,
  error: null,
  port: 'COM5',
  firmware: [2, 5, 9],
  firmwareKnown: true,
  firmwareBroken: false,
  halt: null,
  attention: null,
  pulled: 0,
  calibrating: false,
  screenUpload: null,
  firmwareRequestSeenAt: null,
  activeLayer: 0,
  liveSettings: true,
} as const;
const state = (over: Partial<Record<keyof SessionState, unknown>> = {}) => ({ ...base, ...over }) as unknown as SessionState;

describe('headerStatus', () => {
  it('names every state the snapshot can be in', () => {
    expect(headerStatus(state())).toEqual({
      tone: 'sync',
      pill: 'Syncing',
      detail: 'Firmware 2.5.9 verified · The keyboard already matched the profile',
    });
    expect(headerStatus(state({ pulled: 1 })).detail).toContain('took 1 key record');
    expect(headerStatus(state({ phase: 'disconnected', firmware: null })).pill).toBe('Not connected');
    const busy = headerStatus(state({ phase: 'disconnected', busy: true, error: 'COM5 is busy: close HM Driver' }));
    expect(busy).toMatchObject({ tone: 'listen', pill: 'Port busy', detail: 'COM5 is busy: close HM Driver' });
    expect(headerStatus(state({ phase: 'listening' })).detail).toContain('consistent heartbeats');
    const broken = headerStatus(state({ phase: 'listening', firmwareBroken: true, attention: { kind: 'broken-firmware' } }));
    expect(broken.detail).toBe('Firmware 2.5.9 reported broken · This firmware build is reported broken: the app will not pair with it');
    expect(headerStatus(state({ phase: 'listening', firmwareKnown: false, attention: { kind: 'not-paired' } })).detail).toMatch(
      /^Firmware 2\.5\.9 not verified · Not paired yet/,
    );
  });

  it('puts stops and runs first', () => {
    expect(headerStatus(state({ phase: 'listening', halt: 'firmware-request' })).pill).toBe('Wants firmware');
    expect(headerStatus(state({ phase: 'disconnected', firmwareRequestSeenAt: 1 })).pill).toBe('Wants firmware');
    expect(headerStatus(state({ phase: 'listening', halt: 'identity-changed', attention: { kind: 'halted' } })).pill).toBe('Stopped');
    expect(headerStatus(state({ calibrating: true }))).toMatchObject({ tone: 'run', pill: 'Calibrating' });
    const upload = { state: 'sending', sent: 50, total: 200, idleSecs: 0, error: null };
    expect(headerStatus(state({ screenUpload: upload }))).toMatchObject({ tone: 'run', detail: expect.stringContaining('25%') });
    expect(headerStatus(state({ screenUpload: { ...upload, state: 'done' } })).pill).toBe('Syncing');
  });
});

describe('layerNote', () => {
  const name = (i: number) => `Layer ${i + 1}`;
  it('says what a tab click does', () => {
    expect(layerNote(state(), 5, 5, false, name)?.text).toBe('Fn works while Fn is held: view and edit only');
    expect(layerNote(state({ phase: 'disconnected' }), 0, 5, false, name)?.text).toBe('Not connected: tabs only show a layer');
    expect(layerNote(state(), 0, 5, false, name)).toEqual({ text: 'Active on the keyboard', active: true });
    expect(layerNote(state(), 1, 5, false, name)).toBeNull();
    expect(layerNote(state({ phase: 'listening', liveSettings: false }), 1, 5, false, name)).toEqual({
      text: 'Keyboard stays on Layer 1: switching needs syncing',
      warn: true,
    });
    expect(layerNote(state(), 1, 5, true, name)?.warn).toBe(true);
    expect(layerNote(state({ phase: 'listening', activeLayer: null }), 1, 5, false, name)?.text).toBe(
      'Not syncing: tabs only show a layer',
    );
  });
});

describe('calibrationLost', () => {
  const run = { calibrating: true, phase: 'active' };
  const idle = { calibrating: false, phase: 'active' };
  const gone = { calibrating: false, phase: 'disconnected' };
  it('is set when a run ends by a disconnect', () => {
    expect(calibrationLost(run, gone, false)).toBe(true);
    expect(calibrationLost(run, { calibrating: false, phase: 'busy' }, false)).toBe(true);
    expect(calibrationLost(run, idle, false)).toBe(false); // Stop and save
    expect(calibrationLost(idle, gone, false)).toBe(false); // no run
  });
  it('lasts until the next connection or run', () => {
    expect(calibrationLost(gone, gone, true)).toBe(true);
    expect(calibrationLost(gone, { calibrating: false, phase: 'listening' }, true)).toBe(false);
    expect(calibrationLost(idle, run, true)).toBe(false);
    expect(calibrationLost(idle, idle, true)).toBe(true);
  });
});
