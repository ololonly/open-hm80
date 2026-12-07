import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { LAYERS, type FirmwareVersion } from '../protocol/constants';
import type { HaltReason, RealtimeReport } from '../protocol/host';
import { Profile, type ActuationValues } from '../protocol/profile';
import { installKeyGuard } from './keyGuard';
import type { Attention, Session, SessionState } from './session';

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
  liveSettings: boolean;
  profileStatus: 'ok' | 'missing' | 'corrupt';
  profileError: string | null;
  profileRev: number;
  pendingImport: string | null;
  pairedFirmware: FirmwareVersion | null;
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
  liveSettings: false,
  profileStatus: 'missing',
  profileError: null,
  profileRev: 0,
  pendingImport: null,
  pairedFirmware: null,
};

/** Commands fail with a string; turn it into an Error for the UI. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    throw new Error(String(e));
  }
}

/**
 * The desktop app's session. The Rust core owns the port, the profile and the pairing and publishes snapshots;
 * this follows them and forwards the user's actions as commands, which the core validates.
 */
export class DesktopSession implements Session {
  private listeners = new Set<() => void>();
  private firmwareRequestSeenAt: number | null = null;
  private core = OFFLINE;
  private profile: Profile | null = null;
  private fetchedRev = -1;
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
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getState = (): SessionState => this.snapshot;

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

  async setActuation(layer: number, keys: readonly number[], values: ActuationValues): Promise<void> {
    await call('set_actuation', { layer, keys, ...values });
  }

  async setLighting(layer: number, struct: Uint8Array): Promise<void> {
    await call('set_lighting', { layer, lighting: Array.from(struct) });
  }

  async setGlobals(block: Uint8Array): Promise<void> {
    await call('set_globals', { globals: Array.from(block) });
  }

  private publish(core: CoreSnapshot): void {
    this.core = core;
    // The profile does not ride in the snapshot; fetch it when it changes.
    if (core.profileRev !== this.fetchedRev) {
      this.fetchedRev = core.profileRev;
      void this.fetchProfile(core.profileRev);
    }
    this.notify();
  }

  private async fetchProfile(rev: number): Promise<void> {
    const bytes = await invoke<number[] | null>('get_profile').catch(() => null);
    if (rev !== this.fetchedRev) return; // a newer revision is on its way
    this.profile = bytes ? Profile.fromHmc(Uint8Array.from(bytes)) : null;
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
      // The busy hint travels in `error`; the UI shows it like the web prototype's busy port.
      phase: core.phase === 'busy' ? 'disconnected' : core.phase,
      supported: true,
      firmwareAccepted: false,
      firmwareRequestSeenAt: this.firmwareRequestSeenAt,
      activationBlocker: null,
      desyncs: null,
      lighting: core.lighting.map((s) => (s ? Uint8Array.from(s) : null)),
      globals: core.globals ? Uint8Array.from(core.globals) : null,
      profile: this.profile,
      profileSource: core.pendingImport !== null ? 'imported' : this.profile ? 'stored' : null,
      log: [],
    };
  }
}
