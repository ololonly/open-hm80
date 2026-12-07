import {
  BROKEN_FIRMWARE, LAYERS, formatVersion, isKnownFirmware, sameVersion, type FirmwareVersion,
} from '../protocol/constants';
import { Host, type HaltReason, type RealtimeReport } from '../protocol/host';
import { PacketReader, toHex } from '../protocol/packet';
import { Profile, type ActuationValues } from '../protocol/profile';
import { SerialTransport, findGrantedHm80Port, requestHm80Port, serialSupported } from '../serial/transport';
import {
  loadAcceptedFirmware, loadStoredProfile, storeAcceptedFirmware, storeProfile, type ProfileSource,
} from './storage';

/**
 * - `disconnected`: no port open.
 * - `connecting`: opening the port.
 * - `listening`: reading what the keyboard sends, writing nothing.
 * - `active`: answering the keyboard; the profile is the master copy of its per-key settings.
 */
export type Phase = 'disconnected' | 'connecting' | 'listening' | 'active';

export interface LogEntry {
  at: number;
  direction: 'in' | 'out';
  hex: string;
}

/**
 * Why the desktop app keeps listening and needs the user (`Attention` in src-tauri/src/sync.rs).
 * `halted`: see {@link SessionState.halt}.
 */
export type Attention =
  | { kind: 'not-paired' | 'profile-missing' | 'profile-corrupt' | 'profile-changed' | 'broken-firmware' | 'halted' }
  | { kind: 'firmware-changed'; paired: FirmwareVersion; current: FirmwareVersion };

export interface SessionState {
  supported: boolean;
  phase: Phase;
  /** Last connection problem, in words for the user. */
  error: string | null;
  /** Name of the serial port, where known (desktop app only). */
  port: string | null;
  model: string | null;
  firmware: FirmwareVersion | null;
  /** Whether the reference implementation was verified against this firmware. */
  firmwareKnown: boolean;
  firmwareBroken: boolean;
  /** Whether the user already agreed to talk to this unverified firmware. */
  firmwareAccepted: boolean;
  heartbeats: number;
  halt: HaltReason | null;
  firmwareRequests: number;
  /** When the keyboard last asked for a firmware image (ms since epoch). Survives its replug cycle. */
  firmwareRequestSeenAt: number | null;
  /** Why activation is not possible right now, or null. */
  activationBlocker: string | null;
  pulled: number;
  /** Stream realignments; null where not reported (desktop app). */
  desyncs: number | null;
  realtime: RealtimeReport | null;
  /** Per-layer lighting as the keyboard reported it; null until it arrives (active mode only). */
  lighting: readonly (Uint8Array | null)[];
  globals: Uint8Array | null;
  /** True once lighting and globals have arrived and can be edited. */
  liveSettings: boolean;
  profile: Profile | null;
  profileSource: ProfileSource | null;
  /** Bumps on every profile change, for memoization. */
  profileRev: number;
  /** Desktop app: why it keeps listening and needs the user. Always null in the browser. */
  attention: Attention | null;
  /** Desktop app: name of an imported file waiting for the pairing to be confirmed. */
  pendingImport: string | null;
  /** Desktop app: the firmware version the pairing was confirmed for. */
  pairedFirmware: FirmwareVersion | null;
  /** Desktop app: why the stored profile file could not be used. */
  profileError: string | null;
  log: readonly LogEntry[];
}

/** What the UI needs from a session; implemented by the browser's {@link KeyboardSession} and the desktop app's. */
export interface Session {
  subscribe(listener: () => void): () => void;
  getState(): SessionState;
  /**
   * Take a .hmc file. In the browser it becomes the profile; in the desktop app it waits for confirmation.
   * @throws Error with a user-readable message if the file is not an HM80 profile.
   */
  importProfile(hmc: Uint8Array, name: string): Promise<void>;
  /** The profile as a .hmc file. @throws Error if there is none. */
  exportProfile(): Promise<Uint8Array>;
  /** Set actuation and rapid trigger distances of keys on a layer. @throws Error if refused. */
  setActuation(layer: number, keys: readonly number[], values: ActuationValues): Promise<void>;
  /** Write one layer's lighting struct to the keyboard and keep the profile in step. */
  setLighting(layer: number, struct: Uint8Array): Promise<void>;
  /** Write the global settings block to the keyboard and keep the profile in step. */
  setGlobals(block: Uint8Array): Promise<void>;
}

const LOG_LIMIT = 200;

/**
 * Owns the port, the protocol state machine and the profile, and publishes immutable snapshots for the UI.
 * Connecting always starts in listen mode; nothing is written until {@link activate} is called.
 */
export class KeyboardSession implements Session {
  private transport: SerialTransport | null = null;
  private host: Host | null = null;
  private reader = new PacketReader();
  private profile: Profile | null = null;
  private profileSource: ProfileSource | null = null;
  private profileRev = 0;
  private accepted: FirmwareVersion[] = loadAcceptedFirmware();
  private phase: Phase = 'disconnected';
  private error: string | null = null;
  private firmwareRequestSeenAt: number | null = null;
  private log: LogEntry[] = [];
  private lastLogged = new Map<string, string>();
  private listeners = new Set<() => void>();
  private emitScheduled = false;
  private snapshot: SessionState;

  constructor() {
    const stored = loadStoredProfile();
    if (stored) {
      this.profile = stored.profile;
      this.profileSource = stored.source;
    }
    this.snapshot = this.buildSnapshot();
    if (serialSupported()) {
      navigator.serial.addEventListener('connect', () => void this.reconnect());
      void this.reconnect();
    }
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getState = (): SessionState => this.snapshot;

  /** Ask the user to pick the keyboard, then start listening. Must be called from a user gesture. */
  async connect(): Promise<void> {
    if (this.phase !== 'disconnected') return;
    let port: SerialPort;
    try {
      port = await requestHm80Port();
    } catch {
      return; // the picker was dismissed
    }
    await this.open(port);
  }

  /** Reopen a port the user granted before. The keyboard replugs itself in some states, so this runs on every USB connect. */
  private async reconnect(): Promise<void> {
    if (this.phase !== 'disconnected') return;
    const port = await findGrantedHm80Port().catch(() => null);
    if (port) await this.open(port);
  }

  private async open(port: SerialPort): Promise<void> {
    this.phase = 'connecting';
    this.error = null;
    this.emit();
    this.reader = new PacketReader();
    this.host = new Host();
    this.log = [];
    this.lastLogged.clear();
    try {
      this.transport = await SerialTransport.open(port, {
        onData: (chunk) => this.onData(chunk),
        onClose: (error) => this.onClose(error),
      });
      this.phase = 'listening';
    } catch (e) {
      this.host = null;
      this.phase = 'disconnected';
      this.error =
        e instanceof DOMException && (e.name === 'NetworkError' || e.name === 'InvalidStateError')
          ? 'The port is busy. Close the official HM Driver (check the system tray) and any other program using the keyboard, then connect again.'
          : `Could not open the keyboard's port: ${e instanceof Error ? e.message : String(e)}`;
    }
    this.emit();
  }

  async disconnect(): Promise<void> {
    await this.transport?.close();
  }

  /**
   * Start answering the keyboard. From this moment it downloads every layer of per-key settings that differs
   * from the profile.
   * @param acceptUntestedFirmware the user agreed to talk to a firmware version that was never verified.
   * @throws Error with a user-readable message if activation is not possible.
   */
  activate(acceptUntestedFirmware = false): void {
    const host = this.host;
    if (!host || this.phase !== 'listening') throw new Error('Connect the keyboard first.');
    if (!this.profile) throw new Error('Choose a profile first.');
    const firmware = host.firmware;
    if (firmware && !isKnownFirmware(firmware) && !this.isAccepted(firmware)) {
      if (!acceptUntestedFirmware) throw new Error(`Firmware ${formatVersion(firmware)} has not been verified.`);
      this.accepted = [...this.accepted, firmware];
      storeAcceptedFirmware(this.accepted);
    }
    host.activate(this.profile);
    this.phase = 'active';
    this.emit();
  }

  /** Go back to listening. The keyboard keeps its settings. */
  deactivate(): void {
    if (this.phase !== 'active' || !this.host) return;
    this.host.deactivate();
    this.phase = 'listening';
    this.emit();
  }

  /** Replace the master copy. While active, the keyboard downloads the differences within a second. */
  setProfile(profile: Profile, source: ProfileSource): void {
    this.profile = profile;
    this.profileSource = source;
    this.profileRev++;
    storeProfile(profile, source);
    this.host?.setProfile(profile);
    this.emit();
  }

  /** Apply an edit to a copy of the profile and make that copy the master. */
  editProfile(edit: (draft: Profile) => void): void {
    if (!this.profile || !this.profileSource) return;
    const draft = this.profile.clone();
    edit(draft);
    this.setProfile(draft, this.profileSource);
  }

  async importProfile(hmc: Uint8Array): Promise<void> {
    this.setProfile(Profile.fromHmc(hmc), 'imported');
  }

  async exportProfile(): Promise<Uint8Array> {
    if (!this.profile) throw new Error('There is no profile to export.');
    return this.profile.toHmc();
  }

  async setActuation(layer: number, keys: readonly number[], values: ActuationValues): Promise<void> {
    this.editProfile((draft) => {
      for (const key of keys) {
        draft.set(layer, key, 'init', values.init);
        draft.set(layer, key, 'press', values.press);
        draft.set(layer, key, 'release', values.release);
      }
    });
  }

  /** Write one layer's lighting struct to the keyboard and keep the profile in step. */
  async setLighting(layer: number, struct: Uint8Array): Promise<void> {
    const host = this.host;
    if (!host || this.phase !== 'active' || !host.ready) return;
    host.lighting[layer] = struct.slice();
    this.send(host.lightingPackets());
    this.editProfile((draft) => draft.setLighting(layer, struct));
  }

  /** Write the global settings block to the keyboard and keep the profile in step. */
  async setGlobals(block: Uint8Array): Promise<void> {
    const host = this.host;
    if (!host || this.phase !== 'active' || !host.ready) return;
    host.globals = block.slice();
    this.send([host.globalsPacket()]);
    this.editProfile((draft) => draft.setGlobals(block));
  }

  private isAccepted(firmware: FirmwareVersion): boolean {
    return this.accepted.some((v) => sameVersion(v, firmware));
  }

  private onData(chunk: Uint8Array): void {
    const host = this.host;
    if (!host) return;
    const revBefore = host.stateRev;
    for (const packet of this.reader.push(chunk)) {
      this.record('in', packet);
      this.send(host.handle(packet));
    }
    if (host.firmwareRequests > 0) this.firmwareRequestSeenAt = Date.now();
    if (this.phase === 'active' && host.mode === 'listen') this.phase = 'listening'; // the host halted itself
    if (host.stateRev !== revBefore) this.adoptKeyboardState(host);
    this.scheduleEmit();
  }

  /** Heartbeats arrive ~33 times a second; publish at most one snapshot per frame for them. */
  private scheduleEmit(): void {
    if (this.emitScheduled) return;
    if (typeof requestAnimationFrame !== 'function') return this.emit();
    this.emitScheduled = true;
    requestAnimationFrame(() => this.emit());
  }

  /**
   * Lighting and global settings can also be changed on the keyboard itself (Fn shortcuts), and the keyboard
   * is the authority for them, so the profile follows what it reports.
   */
  private adoptKeyboardState(host: Host): void {
    if (!this.profile || !this.profileSource || this.phase !== 'active' || !host.ready) return;
    const draft = this.profile.clone();
    host.lighting.forEach((s, layer) => draft.setLighting(layer, s!));
    draft.setGlobals(host.globals!);
    if (draft.equals(this.profile)) return;
    this.profile = draft;
    this.profileRev++;
    storeProfile(draft, this.profileSource);
    host.setProfile(draft);
  }

  private send(packets: readonly Uint8Array[]): void {
    if (!packets.length) return;
    for (const p of packets) this.record('out', p);
    this.transport?.write(packets);
  }

  /** Keep a packet in the log only when it differs from the last one with the same direction and command. */
  private record(direction: LogEntry['direction'], packet: Uint8Array): void {
    const key = `${direction}:${packet[0]}`;
    const hex = toHex(packet);
    if (this.lastLogged.get(key) === hex) return;
    this.lastLogged.set(key, hex);
    this.log = [...this.log.slice(-(LOG_LIMIT - 1)), { at: Date.now(), direction, hex }];
  }

  private onClose(error: Error | null): void {
    this.transport = null;
    this.host = null;
    this.phase = 'disconnected';
    this.error = error ? 'The keyboard disconnected.' : null;
    this.emit();
  }

  private emit(): void {
    this.emitScheduled = false;
    this.snapshot = this.buildSnapshot();
    for (const listener of this.listeners) listener();
  }

  private buildSnapshot(): SessionState {
    const host = this.host;
    const firmware = host?.firmware ?? null;
    return {
      supported: serialSupported(),
      phase: this.phase,
      error: this.error,
      port: null,
      model: host?.model ?? null,
      firmware,
      firmwareKnown: firmware !== null && isKnownFirmware(firmware),
      firmwareBroken: firmware !== null && sameVersion(firmware, BROKEN_FIRMWARE),
      firmwareAccepted: firmware !== null && this.isAccepted(firmware),
      heartbeats: host?.heartbeats ?? 0,
      halt: host?.halt ?? null,
      firmwareRequests: host?.firmwareRequests ?? 0,
      firmwareRequestSeenAt: this.firmwareRequestSeenAt,
      activationBlocker: host ? host.activationBlocker() : 'Connect the keyboard first.',
      pulled: host?.pulled ?? 0,
      desyncs: this.reader.desyncs,
      realtime: host?.realtime ?? null,
      lighting: host ? host.lighting.map((s) => (s ? s.slice() : null)) : Array.from({ length: LAYERS }, () => null),
      globals: host?.globals ? host.globals.slice() : null,
      liveSettings: this.phase === 'active' && (host?.ready ?? false),
      profile: this.profile,
      profileSource: this.profileSource,
      profileRev: this.profileRev,
      attention: null,
      pendingImport: null,
      pairedFirmware: null,
      profileError: null,
      log: this.log,
    };
  }
}
