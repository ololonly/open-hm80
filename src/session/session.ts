import { getVersion } from '@tauri-apps/api/app';
import { invoke, type InvokeArgs, type InvokeOptions } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { LAYERS } from '../ui/constants';
import type { ActuationValues } from '../ui/format';
import { calibrationLost } from '../ui/status';
import { installKeyGuard } from './keyGuard';

export type FirmwareVersion = readonly [number, number, number];

/** Why the core stopped answering for the rest of this connection. */
export type HaltReason = 'firmware-request' | 'identity-changed';

/** Live travel of the key that moved last, in micrometers: `LiveKey` in src-tauri/src/snapshot.rs. */
export interface RealtimeReport {
  key: number;
  triggered: boolean;
  depthUm: number;
  /** Depth where the key last released. */
  releaseAtUm: number;
  deepestUm: number;
}

/**
 * Why the app keeps listening and needs the user (`Attention` in src-tauri/src/sync.rs).
 * `halted`: see {@link SessionState.halt}.
 */
export type Attention =
  | { kind: 'not-paired' | 'profile-missing' | 'profile-corrupt' | 'profile-changed' | 'broken-firmware' | 'halted' }
  | { kind: 'firmware-changed'; paired: FirmwareVersion; current: FirmwareVersion };

/** One per-key record, every field: `KeyRecord` in src-tauri/src/snapshot.rs. Distances are in 0.01 mm. */
export interface KeyRecord {
  travel: number;
  init: number;
  press: number;
  release: number;
  mode: number;
  /** What the key sends: [type][code][extra]. */
  action: [number, number, number];
  /** The second action of a key mode that has one. */
  action2: [number, number, number];
  count: number;
  /** In ms, without the jitter bit. */
  time: number;
  jitter: boolean;
  /** A short name for `action`; unknown actions are shown as their bytes. */
  label: string;
  label2: string;
  /** The key mode's name, also for modes that can only be shown, and its tag on the board ('' for Press). */
  modeName: string;
  modeTag: string;
  /** The action the key has out of the box on this layer. */
  factory: [number, number, number];
}

/** An action a key can be given: `ActionChoice` in src-tauri/src/snapshot.rs. */
export interface ActionChoice {
  action: [number, number, number];
  label: string;
}

/** A group of actions a key can be given, as the core offers them. */
export interface ActionGroup {
  name: string;
  actions: ActionChoice[];
}

/**
 * A key mode the app can set: `ModeView` in src-tauri/src/snapshot.rs. What the form calls the action, and the
 * second action, count and time where the mode uses them (null where it does not).
 */
export interface ModeInfo {
  mode: number;
  name: string;
  tag: string;
  action: string;
  action2: string | null;
  count: string | null;
  time: string | null;
  /** Whether the mode takes the random 1-5 ms delay. */
  jitter: boolean;
}

/** Every mode the app can set, and the [min, max] of count and of time in ms. */
export interface Modes {
  modes: ModeInfo[];
  count: [number, number];
  time: [number, number];
}

/** What a key mode is set with; `action2`, `count` and `time` are ignored by modes that do not use them. */
export interface ModeValues {
  mode: number;
  action: readonly number[];
  action2: readonly number[] | null;
  count: number;
  time: number;
  jitter: boolean;
}

/** The profile shown (`ProfileView`): layer names, and `keys[layer][key]` for every key drawn. */
export interface ProfileView {
  names: string[];
  keys: KeyRecord[][];
}

/** One key's calibration as the keyboard reported it. `status`: 2 ok, 1 failed, 0 never calibrated. */
export interface CalibrationView {
  status: number;
  rest: number;
  bottom: number;
  /** Whether the keyboard measured this key in the latest calibration run of this connection. */
  measured: boolean;
}

/** Where a screen upload stands: `ScreenState` in src-tauri/src/snapshot.rs. */
export type ScreenState = 'waiting' | 'sending' | 'done' | 'cancelled' | 'failed' | 'interrupted';

/** The latest screen upload (`ScreenUploadView`). Progress arrives at most about ten times a second. */
export interface ScreenUpload {
  state: ScreenState;
  /** Bytes of the file sent so far, and its length. */
  sent: number;
  total: number;
  /** While running: whole seconds since the keyboard last asked for data. */
  idleSecs: number | null;
  error: string | null;
}

/** An image for the screen, already scaled to fit: RGBA pixels of every frame back to back, and the file's extension. */
export interface ScreenImage {
  width: number;
  height: number;
  /** 1 for a still image; up to 120 for a GIF. */
  frames: number;
  /** The GIF's one delay for all frames, in ms; 0 for a still image. */
  delayMs: number;
  rgba: Uint8Array<ArrayBuffer>;
  /** Only for PNG files, like the reference. */
  alpha: boolean;
  ext: string;
}

/** Where checking for or installing an update stands: `Status` in src-tauri/src/update.rs. */
export type UpdateStatus =
  | { kind: 'idle' | 'checking' }
  | { kind: 'up-to-date' | 'available' | 'installing'; version: string }
  | { kind: 'downloading'; version: string; received: number; total: number | null }
  | { kind: 'failed'; error: string };

/** The updater's state (`UpdateView`): `offer` asks "install?" in the window; `auto` checks in the background. */
export interface UpdateView {
  status: UpdateStatus;
  offer: boolean;
  auto: boolean;
}

const NO_UPDATE: UpdateView = { status: { kind: 'idle' }, offer: false, auto: true };

/** What the Rust core publishes: `Snapshot` in src-tauri/src/snapshot.rs. */
interface CoreSnapshot {
  phase: 'disconnected' | 'busy' | 'listening' | 'active';
  error: string | null;
  port: string | null;
  model: string | null;
  firmware: FirmwareVersion | null;
  firmwareKnown: boolean;
  firmwareBroken: boolean;
  heartbeats: number;
  halt: HaltReason | null;
  firmwareRequests: number;
  realtime: RealtimeReport | null;
  attention: Attention | null;
  pulled: number;
  lighting: (number[] | null)[];
  globals: number[] | null;
  /** The layer the keyboard is on, as it last reported or the app last switched it. */
  activeLayer: number | null;
  /** SOCD pairs of layers 0-2 as the keyboard has them: two key indices per set slot, two slots per layer. */
  socd: ([number, number] | null)[][] | null;
  liveSettings: boolean;
  profileStatus: 'ok' | 'missing' | 'corrupt';
  profileError: string | null;
  profileRev: number;
  /** Bumps when `get_calibration` has something new; the table itself does not ride in the snapshot. */
  calibrationRev: number;
  /** How many keys have reported their calibration in this connection. */
  calibrationKeys: number;
  /** Whether the keyboard was told to start calibrating and not yet to stop, in this connection. */
  calibrating: boolean;
  /** The latest screen upload of this app run; null before the first. */
  screenUpload: ScreenUpload | null;
  pendingImport: string | null;
  pairedFirmware: FirmwareVersion | null;
}

/**
 * - `disconnected`: no keyboard, or its port is busy (the hint is in `error`).
 * - `listening`: reading what the keyboard sends, writing nothing.
 * - `active`: answering the keyboard; the profile is the master copy of its per-key settings.
 */
export type Phase = 'disconnected' | 'listening' | 'active';

export interface SessionState extends Omit<CoreSnapshot, 'phase' | 'lighting' | 'globals'> {
  phase: Phase;
  /** Disconnected because another program holds the port (the hint is in `error`). */
  busy: boolean;
  /** When the keyboard last asked for a firmware image (ms since epoch). Survives its replug cycle. */
  firmwareRequestSeenAt: number | null;
  /** Per-layer lighting as the keyboard reported it; null until it arrives (active mode only). */
  lighting: readonly (Uint8Array | null)[];
  globals: Uint8Array | null;
  /** The pending import if there is one, else the stored profile. */
  profile: ProfileView | null;
  profileSource: 'imported' | 'stored' | null;
  /** Calibration per key index as the keyboard sent it this connection; null where nothing arrived. Read only. */
  calibration: readonly (CalibrationView | null)[];
  /** A calibration run ended by a disconnect, so the keyboard discarded it; until the next run or connection. */
  calibrationLost: boolean;
  /** The updater's state; it has its own event, not the core's snapshot. */
  update: UpdateView;
}

const OFFLINE: CoreSnapshot = {
  phase: 'disconnected',
  error: null,
  port: null,
  model: null,
  firmware: null,
  firmwareKnown: false,
  firmwareBroken: false,
  heartbeats: 0,
  halt: null,
  firmwareRequests: 0,
  realtime: null,
  attention: null,
  pulled: 0,
  lighting: Array.from({ length: LAYERS }, () => null),
  globals: null,
  activeLayer: null,
  socd: null,
  liveSettings: false,
  profileStatus: 'missing',
  profileError: null,
  profileRev: 0,
  calibrationRev: 0,
  calibrationKeys: 0,
  calibrating: false,
  screenUpload: null,
  pendingImport: null,
  pairedFirmware: null,
};

/** Commands fail with a string; turn it into an Error for the UI. */
async function call<T>(command: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  try {
    return await invoke<T>(command, args, options);
  } catch (e) {
    throw new Error(String(e));
  }
}

/**
 * The Rust core owns the port, the profile and the pairing and publishes snapshots; this follows them and
 * forwards the user's actions as commands, which the core validates.
 */
export class Session {
  private listeners = new Set<() => void>();
  private firmwareRequestSeenAt: number | null = null;
  private core = OFFLINE;
  private profile: ProfileView | null = null;
  private fetchedRev = -1;
  private calibration: readonly (CalibrationView | null)[] = [];
  private fetchedCalibrationRev = 0;
  private calibrationLost = false;
  private update = NO_UPDATE;
  private snapshot = this.toState();

  constructor() {
    // Release builds are an app, not a browser: no context menu, except on text fields (copy, paste).
    if (import.meta.env.PROD) {
      document.addEventListener('contextmenu', (e) => {
        if (!(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) e.preventDefault();
      });
    }
    installKeyGuard();
    let heard = false;
    void listen<CoreSnapshot>('state', (event) => {
      heard = true;
      this.publish(event.payload);
    })
      .then(() => invoke<CoreSnapshot>('get_state'))
      .then((core) => heard || this.publish(core))
      .catch((e: unknown) => this.publish({ ...OFFLINE, error: `The app core is unreachable: ${String(e)}` }));
    let heardUpdate = false;
    const setUpdate = (update: UpdateView) => {
      this.update = update;
      this.notify();
    };
    void listen<UpdateView>('update', (event) => {
      heardUpdate = true;
      setUpdate(event.payload);
    })
      .then(() => invoke<UpdateView>('get_update'))
      .then((update) => heardUpdate || setUpdate(update))
      .catch(() => {});
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getState = (): SessionState => this.snapshot;

  /**
   * Take a .hmc file; it waits for the pairing to be confirmed.
   * @throws Error with a user-readable message if the file is not an HM80 profile.
   */
  async importProfile(hmc: Uint8Array, name: string): Promise<void> {
    await call('import_profile', { bytes: Array.from(hmc), name });
  }

  /** Discard the imported profile that waits for confirmation. */
  async discardImport(): Promise<void> {
    await call('discard_import');
  }

  /**
   * Make the imported (or else the stored) profile the master copy. The keyboard then downloads every layer
   * that differs. `firmware` is the version the user was shown; the core refuses if the keyboard reports another.
   */
  async confirmPairing(firmware: FirmwareVersion): Promise<void> {
    await call('confirm_pairing', { firmware });
  }

  /** Ask where to save the stored profile and write it there. Resolves to the path, or null if cancelled. */
  async saveProfile(): Promise<string | null> {
    return call<string | null>('save_profile');
  }

  /** Set actuation and rapid trigger distances of keys on a layer. @throws Error if refused. */
  async setActuation(layer: number, keys: readonly number[], values: ActuationValues): Promise<void> {
    await call('set_actuation', { layer, keys, ...values });
  }

  /** Every action a key can be given, grouped and named. */
  async getActions(): Promise<ActionGroup[]> {
    return call<ActionGroup[]>('get_actions');
  }

  /** Make keys on a layer plain keys sending `action`. @throws Error if refused (e.g. the last Fn key). */
  async assignAction(layer: number, keys: readonly number[], action: readonly number[]): Promise<void> {
    await call('assign_action', { layer, keys, action });
  }

  /** Every key mode the app can set, with its fields and their ranges. */
  async getModes(): Promise<Modes> {
    return call<Modes>('get_modes');
  }

  /** Give keys on a layer a key mode. @throws Error if refused (e.g. a mode on a layer or Fn key). */
  async setKeyMode(layer: number, keys: readonly number[], values: ModeValues): Promise<void> {
    await call('set_key_mode', { layer, keys, ...values });
  }

  /** Put keys on a layer back to their factory assignment. @throws Error if refused. */
  async restoreKeys(layer: number, keys: readonly number[]): Promise<void> {
    await call('restore_keys', { layer, keys });
  }

  /** Write one layer's lighting struct to the keyboard and keep the profile in step. */
  async setLighting(layer: number, struct: Uint8Array): Promise<void> {
    await call('set_lighting', { layer, lighting: Array.from(struct) });
  }

  /** Turn all lights on or off. Only this setting changes on the keyboard. @throws Error if refused. */
  async setLightsOn(on: boolean): Promise<void> {
    await call('set_lights_on', { on });
  }

  /** Turn the lights off after `minutes` idle minutes, 0 for never. @throws Error if refused. */
  async setAutoOff(minutes: number): Promise<void> {
    await call('set_auto_off', { minutes });
  }

  /** Turn the indicator light on or off. @throws Error if refused. */
  async setIndicator(on: boolean): Promise<void> {
    await call('set_indicator', { on });
  }

  /** Start calibrating (`19 01`). @throws Error if refused (not syncing). */
  async startCalibration(): Promise<void> {
    await call('start_calibration');
  }

  /** Stop calibrating and save what was measured (`19 00`). @throws Error if refused. */
  async stopCalibration(): Promise<void> {
    await call('stop_calibration');
  }

  /**
   * Upload an image or GIF to the keyboard's screen. The pixels go as the raw request body, the rest as headers:
   * a long GIF is ~15 MB of RGBA. @throws Error if refused (not syncing, calibrating, bad image).
   */
  async startScreenUpload(image: ScreenImage): Promise<void> {
    await call('start_screen_upload', image.rgba, {
      headers: {
        'Screen-Ext': image.ext,
        'Screen-Width': String(image.width),
        'Screen-Height': String(image.height),
        'Screen-Frames': String(image.frames),
        'Screen-Delay': String(image.delayMs),
        'Screen-Alpha': String(image.alpha),
      },
    });
  }

  /** Cancel the running screen upload (`1D 06`). */
  async cancelScreenUpload(): Promise<void> {
    await call('cancel_screen_upload');
  }

  /** Switch the keyboard to a layer among 0-4. @throws Error if refused (not syncing, the Fn layer). */
  async setActiveLayer(layer: number): Promise<void> {
    await call('set_active_layer', { layer });
  }

  /** Make two keys SOCD pair `pair` (0-1) of a layer (0-2). @throws Error if refused (e.g. a key in the other pair). */
  async setSocdPair(layer: number, pair: number, a: number, b: number): Promise<void> {
    await call('set_socd_pair', { layer, pair, a, b });
  }

  /** Clear SOCD pair `pair` of a layer. @throws Error if refused. */
  async clearSocdPair(layer: number, pair: number): Promise<void> {
    await call('clear_socd_pair', { layer, pair });
  }

  /** Lock or unlock the Win key on a layer. @throws Error if refused. */
  async setWinLock(layer: number, locked: boolean): Promise<void> {
    await call('set_win_lock', { layer, locked });
  }

  /** The app's version, from Cargo.toml. */
  appVersion = (): Promise<string> => getVersion();

  /** Check for updates like the tray item does; the answer arrives in `update`. */
  async checkForUpdates(): Promise<void> {
    await call('check_for_updates');
  }

  /** Install the update found and restart. The core keeps its refusals (calibrating, uploading, an import waits). */
  async installUpdate(): Promise<void> {
    await call('install_update');
  }

  /** "Later": do not ask about this version again until the user checks by hand. */
  async dismissUpdate(): Promise<void> {
    await call('dismiss_update');
  }

  /** Turn background update checks on or off. @throws Error if the setting could not be saved. */
  async setAutoUpdate(on: boolean): Promise<void> {
    await call('set_auto_update', { on });
  }

  private publish(core: CoreSnapshot): void {
    this.calibrationLost = calibrationLost(this.core, core, this.calibrationLost);
    this.core = core;
    // The profile does not ride in the snapshot; fetch it when it changes.
    if (core.profileRev !== this.fetchedRev) {
      this.fetchedRev = core.profileRev;
      void this.fetchProfile(core.profileRev);
    }
    if (core.calibrationRev !== this.fetchedCalibrationRev) {
      this.fetchedCalibrationRev = core.calibrationRev;
      void this.fetchCalibration(core.calibrationRev);
    }
    this.notify();
  }

  private async fetchCalibration(rev: number): Promise<void> {
    const table = await invoke<(CalibrationView | null)[]>('get_calibration').catch(() => []);
    if (rev !== this.fetchedCalibrationRev) return;
    this.calibration = table;
    this.notify();
  }

  private async fetchProfile(rev: number): Promise<void> {
    const profile = await invoke<ProfileView | null>('get_profile').catch(() => null);
    if (rev !== this.fetchedRev) return; // a newer revision is on its way
    this.profile = profile;
    this.notify();
  }

  private notify(): void {
    this.snapshot = this.toState();
    for (const listener of this.listeners) listener();
  }

  private toState(): SessionState {
    const core = this.core;
    // The keyboard replugs itself while it wants firmware, and every connection starts with a fresh count.
    if (core.firmwareRequests > 0) this.firmwareRequestSeenAt = Date.now();
    return {
      ...core,
      // The busy hint travels in `error`, which the UI shows while disconnected.
      phase: core.phase === 'busy' ? 'disconnected' : core.phase,
      busy: core.phase === 'busy',
      firmwareRequestSeenAt: this.firmwareRequestSeenAt,
      lighting: core.lighting.map((s) => (s ? Uint8Array.from(s) : null)),
      globals: core.globals ? Uint8Array.from(core.globals) : null,
      profile: this.profile,
      calibration: this.calibration,
      calibrationLost: this.calibrationLost,
      update: this.update,
      profileSource: core.pendingImport !== null ? 'imported' : this.profile ? 'stored' : null,
    };
  }
}
