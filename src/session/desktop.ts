import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { LAYERS, type FirmwareVersion } from '../protocol/constants';
import type { HaltReason, RealtimeReport } from '../protocol/host';
import type { SessionState } from './session';

/** What the Rust core publishes: `Snapshot` in src-tauri/src/snapshot.rs. */
interface CoreSnapshot {
  phase: 'disconnected' | 'busy' | 'listening';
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
};

const NO_LIGHTING: readonly null[] = Array.from({ length: LAYERS }, () => null);

/**
 * The desktop app's session. The Rust core owns the port and publishes snapshots; this only follows them.
 * The desktop app only listens for now, so this has none of {@link KeyboardSession}'s actions and no profile.
 */
export class DesktopSession {
  private listeners = new Set<() => void>();
  private firmwareRequestSeenAt: number | null = null;
  private snapshot = this.toState(OFFLINE);

  constructor() {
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

  private publish(core: CoreSnapshot): void {
    this.snapshot = this.toState(core);
    for (const listener of this.listeners) listener();
  }

  private toState(core: CoreSnapshot): SessionState {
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
      pulled: 0,
      desyncs: null,
      lighting: NO_LIGHTING,
      globals: null,
      liveSettings: false,
      profile: null,
      profileSource: null,
      profileRev: 0,
      log: [],
    };
  }
}
