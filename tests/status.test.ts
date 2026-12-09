import { describe, expect, it } from 'vitest';
import type { SessionState } from '../src/session/session';
import { calibrationLost, headerStatus, layerNote, pairingView, updateBlock, updateLine } from '../src/ui/status';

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

describe('pairingView', () => {
  const paired = { pendingImport: null, profileStatus: 'ok', pairedFirmware: [2, 5, 9] } as const;
  const view = (over: Partial<Record<keyof SessionState, unknown>> = {}) => pairingView(state({ ...paired, ...over }));
  const statuses = (v: ReturnType<typeof pairingView>) => v?.steps.map((s) => s.status);

  it('is there only when the user is needed', () => {
    expect(view()).toBeNull(); // syncing
    expect(view({ phase: 'disconnected' })).toBeNull();
    expect(view({ phase: 'listening', attention: null })).toBeNull(); // paired, settling
    expect(view({ phase: 'listening', halt: 'identity-changed', attention: { kind: 'halted' } })).toBeNull(); // banners
    expect(view({ phase: 'disconnected', pairedFirmware: null })).toBeNull(); // before the core is heard from
  });

  it('walks a first connection through three steps', () => {
    const settling = view({ phase: 'listening', attention: null, pairedFirmware: null, firmware: null });
    expect(settling?.heading).toBe('Set up your HM80');
    expect(statuses(settling)).toEqual(['current', 'done', 'todo']);
    expect(settling?.confirmable).toBe(false);

    const noProfile = view({ phase: 'listening', attention: { kind: 'profile-missing' }, pairedFirmware: null, profileStatus: 'missing' });
    expect(statuses(noProfile)).toEqual(['done', 'current', 'todo']);
    expect(noProfile?.steps[0].detail).toBe('COM5 · firmware 2.5.9 verified');
    expect(noProfile?.confirmable).toBe(false);
    expect(noProfile?.reason).toContain('never falls back to factory defaults');

    const imported = view({
      phase: 'listening',
      attention: { kind: 'profile-missing' },
      pairedFirmware: null,
      profileStatus: 'missing',
      pendingImport: 'config.m14.hmc',
    });
    expect(statuses(imported)).toEqual(['done', 'done', 'current']);
    expect(imported?.steps[1]).toMatchObject({ title: 'Profile imported', detail: 'config.m14.hmc' });
    expect(imported?.confirmable).toBe(true);
    expect(imported?.lead).toMatch(/only listens/);
  });

  it('asks again for every reason that needs a confirmation, and explains it', () => {
    for (const attention of [
      { kind: 'not-paired' },
      { kind: 'firmware-changed', paired: [2, 5, 7], current: [2, 5, 9] },
      { kind: 'profile-changed' },
    ]) {
      const v = view({ phase: 'listening', attention });
      expect(v?.confirmable).toBe(true);
      expect(statuses(v)).toEqual(['done', 'done', 'current']);
      expect(v?.reason).toBeTruthy();
    }
    expect(view({ phase: 'listening', attention: { kind: 'firmware-changed', paired: [2, 5, 7], current: [2, 5, 9] } })?.reason).toBe(
      'The keyboard now runs firmware 2.5.9. The pairing was confirmed for 2.5.7.',
    );
    const corrupt = view({ phase: 'listening', attention: { kind: 'profile-corrupt' }, profileStatus: 'corrupt' });
    expect(corrupt?.heading).toBe('Confirm the pairing again');
    expect(corrupt?.confirmable).toBe(false);
    expect(corrupt?.steps[1].detail).toBe('The stored file cannot be read');
  });

  it('lets an import replace the profile while syncing', () => {
    const v = view({ pendingImport: 'backup.hmc' });
    expect(v?.confirmable).toBe(true);
    expect(v?.lead).toMatch(/keeps syncing/);
    // Unplugged with the import waiting: nothing to confirm until it is back.
    const gone = view({ phase: 'disconnected', firmware: null, pendingImport: 'backup.hmc' });
    expect(statuses(gone)).toEqual(['current', 'done', 'todo']);
    expect(gone?.confirmable).toBe(false);
  });

  it('never confirms where the core refuses', () => {
    const broken = view({ phase: 'listening', attention: { kind: 'broken-firmware' }, firmwareBroken: true });
    expect(statuses(broken)).toEqual(['blocked', 'done', 'todo']);
    expect(broken?.confirmable).toBe(false);
    const halted = view({ phase: 'listening', attention: { kind: 'halted' }, pendingImport: 'a.hmc' });
    expect(halted?.steps[0].status).toBe('blocked');
    expect(halted?.confirmable).toBe(false);
    expect(view({ phase: 'listening', attention: null, pendingImport: 'a.hmc' })?.confirmable).toBe(false); // settling
  });
});

describe('updates', () => {
  it('says where a check or an install stands', () => {
    expect(updateLine({ kind: 'idle' })).toBeNull();
    expect(updateLine({ kind: 'checking' })).toEqual({ text: 'Checking for updates…' });
    expect(updateLine({ kind: 'up-to-date', version: '0.8.0' })).toEqual({ text: 'Up to date (0.8.0).', tone: 'ok' });
    expect(updateLine({ kind: 'available', version: '0.9.0' })?.text).toBe('open-hm80 0.9.0 is available.');
    expect(updateLine({ kind: 'downloading', version: '0.9.0', received: 512, total: 2048 })?.text).toBe(
      'Downloading open-hm80 0.9.0… 25%',
    );
    expect(updateLine({ kind: 'downloading', version: '0.9.0', received: 3 * 1048576, total: null })?.text).toBe(
      'Downloading open-hm80 0.9.0… 3.0 MB',
    );
    expect(updateLine({ kind: 'failed', error: 'offline' })).toEqual({ text: 'offline', tone: 'warn' });
  });

  it('waits for an import, calibration and a screen upload', () => {
    const idle = { pendingImport: null, calibrating: false, screenUpload: null };
    expect(updateBlock(idle)).toBeNull();
    expect(updateBlock({ ...idle, pendingImport: 'a.hmc' })).toMatch(/imported profile/);
    expect(updateBlock({ ...idle, calibrating: true })).toMatch(/Stop calibration/);
    const upload = { state: 'sending', sent: 1, total: 2, idleSecs: 0, error: null } as const;
    expect(updateBlock({ ...idle, screenUpload: upload })).toMatch(/screen upload/);
    expect(updateBlock({ ...idle, screenUpload: { ...upload, state: 'done' } })).toBeNull();
  });
});
