import {
  Cmd, GLOBALS_SIZE, LAYERS, LIGHTING_SIZE, MODEL, NKEYS, SLOTS, sameVersion, type FirmwareVersion,
} from './constants';
import { pkt } from './packet';
import type { Profile } from './profile';

/** Heartbeats with the same model and firmware version that must be seen before the host may answer. */
export const MIN_STABLE_HEARTBEATS = 3;

/**
 * Why the host stopped answering for the rest of this connection.
 * - `firmware-request`: the keyboard asked for a firmware image. Answering would start a flash.
 * - `identity-changed`: a heartbeat reported another model or firmware version than the one the host echoes.
 */
export type HaltReason = 'firmware-request' | 'identity-changed';

/** Live travel of the key that moved last, as carried by every heartbeat. Depths are in micrometers. */
export interface RealtimeReport {
  key: number;
  triggered: boolean;
  depthUm: number;
  /** Depth where the key last released. */
  releaseAtUm: number;
  deepestUm: number;
}

export interface CalibrationEntry {
  /** 2 = calibrated, 1 = failed, 0 = never. */
  status: number;
  rest: number;
  bottom: number;
}

const clampUm = (v: number): number => Math.max(-100, Math.min(v, 4200));
const int16 = (p: Uint8Array, o: number): number => ((p[o]! | (p[o + 1]! << 8)) << 16) >> 16;
const uint16 = (p: Uint8Array, o: number): number => p[o]! | (p[o + 1]! << 8);

/**
 * Host side of the HM80 configuration protocol, as a pure state machine: feed it packets from the keyboard,
 * get back the packets to write.
 *
 * Safety model. The keyboard starts a firmware update when the version in the host's hello differs from its
 * own, and it overwrites its per-key settings with the host's when the layer CRCs differ. So this class:
 * - starts in `listen` mode, where it parses everything and never produces a reply;
 * - only enters `active` mode on an explicit {@link activate} call, after several consistent heartbeats from
 *   the expected model, and then always echoes the keyboard's own firmware version;
 * - never answers firmware requests (0x14 / 0x15), and stops answering anything once one is seen or once the
 *   keyboard's reported identity changes.
 */
export class Host {
  private active = false;
  private pinnedFirmware: FirmwareVersion | null = null;
  private profile: Profile | null = null;

  halt: HaltReason | null = null;
  model: string | null = null;
  firmware: FirmwareVersion | null = null;
  heartbeats = 0;
  /** Consecutive heartbeats reporting the current model and firmware. */
  stableHeartbeats = 0;
  firmwareRequests = 0;
  /** Per-key records the keyboard downloaded from the host since activation. */
  pulled = 0;
  /** Bumps whenever the keyboard pushes lighting or global settings. */
  stateRev = 0;
  /** Per-layer lighting structs as pushed by the keyboard, null until received. */
  readonly lighting: (Uint8Array | null)[] = Array.from({ length: LAYERS }, () => null);
  globals: Uint8Array | null = null;
  realtime: RealtimeReport | null = null;
  readonly calibration = new Map<number, CalibrationEntry>();

  get mode(): 'listen' | 'active' {
    return this.active ? 'active' : 'listen';
  }

  /** True once the keyboard has pushed its lighting and global state. */
  get ready(): boolean {
    return this.globals !== null && this.lighting.every((l) => l !== null);
  }

  /** Why {@link activate} would refuse right now, in words for the user, or null if it would not. */
  activationBlocker(): string | null {
    if (this.halt === 'firmware-request') return 'The keyboard is asking for a firmware image.';
    if (this.halt === 'identity-changed') return 'The keyboard changed its reported model or firmware mid-session.';
    if (this.model === null || this.firmware === null) return 'No heartbeat from the keyboard yet.';
    if (this.model !== MODEL) return `The device reports model "${this.model}", not the HM80 ("${MODEL}").`;
    if (this.stableHeartbeats < MIN_STABLE_HEARTBEATS) return 'Waiting for a few consistent heartbeats.';
    return null;
  }

  /**
   * Start answering the keyboard with this profile as the master copy of the per-key settings.
   * The keyboard will download every layer whose CRC differs from the profile's.
   * @throws Error if {@link activationBlocker} reports a problem.
   */
  activate(profile: Profile): void {
    const blocker = this.activationBlocker();
    if (blocker) throw new Error(blocker);
    this.profile = profile;
    this.pinnedFirmware = this.firmware;
    this.active = true;
  }

  /** Stop answering. The keyboard keeps working on its stored settings. */
  deactivate(): void {
    this.active = false;
  }

  /** Replace the master copy. In active mode the keyboard picks up the difference on its next heartbeat. */
  setProfile(profile: Profile): void {
    this.profile = profile;
  }

  /** The heartbeat reply: the keyboard's own firmware version and a CRC-32 per layer. */
  hello(): Uint8Array {
    if (!this.profile || !this.pinnedFirmware) throw new Error('hello() needs an active host');
    const body = new Uint8Array(1 + 3 + LAYERS * 4 + 1);
    const view = new DataView(body.buffer);
    body[0] = Cmd.Heartbeat;
    body.set(this.pinnedFirmware, 1);
    this.profile.crcs().forEach((crc, i) => view.setUint32(4 + i * 4, crc, true));
    // Last byte flags the official app's calibration page; left at 0.
    return pkt(body);
  }

  /** All six lighting structs, the way the official app sends any lighting change. Only while active. */
  lightingPackets(): Uint8Array[] {
    if (!this.active) throw new Error('only an active host writes lighting');
    return this.lighting.map((s, layer) => {
      if (!s) throw new Error('lighting state has not arrived from the keyboard yet');
      return pkt([Cmd.Lighting, layer, ...s]);
    });
  }

  /** The global settings block as a packet. Only while active. */
  globalsPacket(): Uint8Array {
    if (!this.active) throw new Error('only an active host writes global settings');
    if (!this.globals) throw new Error('global state has not arrived from the keyboard yet');
    return pkt([Cmd.Globals, ...this.globals]);
  }

  /** Process one packet from the keyboard. Returns the packets to write back (always none in listen mode). */
  handle(p: Uint8Array): Uint8Array[] {
    switch (p[0]) {
      case Cmd.FirmwareRequest:
      case Cmd.FirmwareChunk:
        this.firmwareRequests++;
        this.stop('firmware-request');
        return [];
      case Cmd.Heartbeat:
        return this.onHeartbeat(p);
      case Cmd.PullRecord: {
        const layer = p[1]!;
        const key = p[2]!;
        if (!this.active || !this.profile || layer >= LAYERS || key >= SLOTS) return [];
        this.pulled++;
        return [pkt([Cmd.PullRecord, layer, key, ...this.profile.record(layer, key)])];
      }
      case Cmd.Lighting:
        if (p[1]! < LAYERS) {
          this.lighting[p[1]!] = p.slice(2, 2 + LIGHTING_SIZE);
          this.stateRev++;
        }
        return [];
      case Cmd.Globals:
        this.globals = p.slice(1, 1 + GLOBALS_SIZE);
        this.stateRev++;
        return [];
      case Cmd.Calibration:
        this.onCalibration(p);
        return [];
      default:
        return [];
    }
  }

  private stop(reason: HaltReason): void {
    this.halt = reason;
    this.active = false;
  }

  private onHeartbeat(p: Uint8Array): Uint8Array[] {
    const model = String.fromCharCode(...p.subarray(1, 5));
    const firmware: FirmwareVersion = [p[6]!, p[7]!, p[8]!];
    this.heartbeats++;
    if (this.model === model && this.firmware && sameVersion(this.firmware, firmware)) {
      this.stableHeartbeats++;
    } else {
      this.model = model;
      this.firmware = firmware;
      this.stableHeartbeats = 1;
    }
    if (this.active && !(this.pinnedFirmware && sameVersion(this.pinnedFirmware, firmware) && model === MODEL)) {
      // A stray packet, or the keyboard really changed. Either way, echoing a version is no longer safe.
      this.stop('identity-changed');
      return [];
    }
    const key = p[10]!;
    this.realtime =
      key === 0xff || key >= NKEYS
        ? null
        : {
            key,
            triggered: p[11] !== 0,
            depthUm: clampUm(int16(p, 12)),
            releaseAtUm: clampUm(int16(p, 14)),
            deepestUm: clampUm(int16(p, 16)),
          };
    return this.active ? [this.hello()] : [];
  }

  /** Whole calibration table, five keys a packet; 0xFE in byte 7 marks a single key that was just calibrated. */
  private onCalibration(p: Uint8Array): void {
    const entries = p[7] === 0xfe ? 1 : 5;
    for (let i = 0; i < entries; i++) {
      const o = 1 + i * 6;
      const key = p[o]!;
      if (key < NKEYS) {
        this.calibration.set(key, { status: p[o + 1]!, rest: uint16(p, o + 2), bottom: uint16(p, o + 4) });
      }
    }
  }
}
