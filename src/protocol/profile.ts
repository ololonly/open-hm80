import { unzlibSync, zlibSync } from 'fflate';
import {
  GLOBALS_SIZE, LAYERS, LIGHTING_SIZE, NAME_LEN, NKEYS, OFF_GLOBALS, OFF_KEYS, OFF_LIGHTING, OFF_NAMES,
  PROFILE_SIZE, RECORD_SIZE, SLOTS,
} from './constants';
import { crc32 } from './crc32';
import { FACTORY_HMC_BASE64 } from './factoryProfile';

/** Numeric fields of a per-key record. Distances are in 0.01 mm. */
const NUMERIC_FIELDS = {
  /** Full travel of the switch as calibrated. Calibration data, not a setting. */
  travel: { offset: 0, size: 2 },
  /** Dead zone at the top before the first actuation. */
  init: { offset: 2, size: 1 },
  /** How far the key must go down to trigger (rapid trigger press distance). */
  press: { offset: 3, size: 2 },
  /** How far the key must come up to release (rapid trigger reset distance). */
  release: { offset: 5, size: 2 },
  /** Key mode: 0 plain, 1 press/release, 2 tap/hold, 3 N rapid fire, 4 rapid fire, 6 light/heavy. */
  mode: { offset: 7, size: 1 },
  count: { offset: 14, size: 2 },
  time: { offset: 16, size: 2 },
} as const;

/** What a key sends: [type][code][extra]. */
const ACTION_FIELDS = { action: 8, action2: 11 } as const;

export type NumericField = keyof typeof NUMERIC_FIELDS;
export type ActionField = keyof typeof ACTION_FIELDS;

export class ProfileFormatError extends Error {}

const decoder = new TextDecoder('utf-8');
const encoder = new TextEncoder();

function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/**
 * The host-side state struct of the HM80, in the same .hmc format as the official Windows app,
 * so profiles move both ways.
 *
 * The keyboard never reports its per-key settings. The host keeps the master copy and tells the keyboard a
 * CRC-32 of each layer; the keyboard then downloads every record of a layer whose CRC differs. Whatever
 * profile is active when the host starts answering heartbeats therefore overwrites the keyboard.
 */
export class Profile {
  private constructor(private readonly b: Uint8Array) {}

  /**
   * Parse a .hmc file (Qt qCompress: big-endian uncompressed size, then a zlib stream).
   * @throws ProfileFormatError if the file is not an HM80 profile.
   */
  static fromHmc(hmc: Uint8Array): Profile {
    if (hmc.length < 6) throw new ProfileFormatError('The file is too short to be a profile.');
    const declared = new DataView(hmc.buffer, hmc.byteOffset, hmc.byteLength).getUint32(0, false);
    let raw: Uint8Array;
    try {
      raw = unzlibSync(hmc.subarray(4));
    } catch {
      throw new ProfileFormatError('The file is not a compressed .hmc profile.');
    }
    if (declared !== PROFILE_SIZE || raw.length !== PROFILE_SIZE || raw[0] !== 3) {
      throw new ProfileFormatError('This is not an HM80 (m14) profile.');
    }
    return new Profile(raw);
  }

  /** The profile of a keyboard that was never customized. */
  static factory(): Profile {
    return Profile.fromHmc(base64ToBytes(FACTORY_HMC_BASE64));
  }

  toHmc(): Uint8Array {
    const body = zlibSync(this.b);
    const out = new Uint8Array(4 + body.length);
    new DataView(out.buffer).setUint32(0, PROFILE_SIZE, false);
    out.set(body, 4);
    return out;
  }

  clone(): Profile {
    return new Profile(this.b.slice());
  }

  /** The raw struct. Treat as read-only. */
  get raw(): Uint8Array {
    return this.b;
  }

  equals(other: Profile): boolean {
    return this.b.length === other.b.length && this.b.every((v, i) => v === other.b[i]);
  }

  private recordOffset(layer: number, key: number): number {
    if (layer < 0 || layer >= LAYERS || key < 0 || key >= SLOTS) {
      throw new RangeError(`no record for layer ${layer}, key ${key}`);
    }
    return OFF_KEYS + (layer * SLOTS + key) * RECORD_SIZE;
  }

  /** A copy of one 18-byte per-key record. */
  record(layer: number, key: number): Uint8Array {
    const o = this.recordOffset(layer, key);
    return this.b.slice(o, o + RECORD_SIZE);
  }

  get(layer: number, key: number, field: NumericField): number {
    const { offset, size } = NUMERIC_FIELDS[field];
    const o = this.recordOffset(layer, key) + offset;
    return size === 1 ? this.b[o]! : this.b[o]! | (this.b[o + 1]! << 8);
  }

  set(layer: number, key: number, field: NumericField, value: number): void {
    const { offset, size } = NUMERIC_FIELDS[field];
    const max = size === 1 ? 0xff : 0xffff;
    if (!Number.isInteger(value) || value < 0 || value > max) {
      throw new RangeError(`${field} must be an integer in 0..${max}, got ${value}`);
    }
    const o = this.recordOffset(layer, key) + offset;
    this.b[o] = value & 0xff;
    if (size === 2) this.b[o + 1] = value >> 8;
  }

  action(layer: number, key: number, field: ActionField = 'action'): Uint8Array {
    const o = this.recordOffset(layer, key) + ACTION_FIELDS[field];
    return this.b.slice(o, o + 3);
  }

  /** CRC-32 of each layer's 84 real key records: what the hello packet carries. */
  crcs(): number[] {
    return Array.from({ length: LAYERS }, (_, layer) =>
      crc32(this.b.subarray(this.recordOffset(layer, 0), this.recordOffset(layer, 0) + NKEYS * RECORD_SIZE)),
    );
  }

  name(layer: number): string {
    const o = OFF_NAMES + layer * NAME_LEN;
    const field = this.b.subarray(o, o + NAME_LEN);
    const end = field.indexOf(0);
    return decoder.decode(end < 0 ? field : field.subarray(0, end)) || `Layer ${layer + 1}`;
  }

  /** Store a layer's name: UTF-8, null-terminated, cut to fit without splitting a character. */
  setName(layer: number, name: string): void {
    let data = encoder.encode(name);
    if (data.length > NAME_LEN - 1) {
      let end = NAME_LEN - 1;
      while (end > 0 && (data[end]! & 0xc0) === 0x80) end--; // do not cut inside a multi-byte character
      data = data.subarray(0, end);
    }
    const o = OFF_NAMES + layer * NAME_LEN;
    this.b.fill(0, o, o + NAME_LEN);
    this.b.set(data, o);
  }

  /** 5-byte lighting struct of a layer: [effect bits][hue][saturation][brightness][speed]. */
  lighting(layer: number): Uint8Array {
    const o = OFF_LIGHTING + layer * LIGHTING_SIZE;
    return this.b.slice(o, o + LIGHTING_SIZE);
  }

  setLighting(layer: number, data: Uint8Array): void {
    if (data.length !== LIGHTING_SIZE) throw new RangeError(`lighting struct must be ${LIGHTING_SIZE} bytes`);
    this.b.set(data, OFF_LIGHTING + layer * LIGHTING_SIZE);
  }

  /** 21-byte global settings block. */
  globals(): Uint8Array {
    return this.b.slice(OFF_GLOBALS, OFF_GLOBALS + GLOBALS_SIZE);
  }

  setGlobals(data: Uint8Array): void {
    if (data.length !== GLOBALS_SIZE) throw new RangeError(`globals block must be ${GLOBALS_SIZE} bytes`);
    this.b.set(data, OFF_GLOBALS);
  }
}

export interface ActuationValues {
  init: number;
  press: number;
  release: number;
}

/**
 * Why these actuation values cannot be used on a key with the given travel, or null if they can.
 * All values are in 0.01 mm. The limits are the ones the reference implementation enforces.
 */
export function actuationProblem({ init, press, release }: ActuationValues, travel: number): string | null {
  const mm = (v: number) => (v / 100).toFixed(2);
  if (press < 1 || release < 1 || init + press < 10) {
    return 'Actuation and reset must be at least 0.01 mm, and initial + actuation at least 0.10 mm.';
  }
  if (init + press > travel) {
    return `Initial + actuation is ${mm(init + press)} mm, deeper than the key travel (${mm(travel)} mm).`;
  }
  if (release > travel) return `Reset is ${mm(release)} mm, deeper than the key travel (${mm(travel)} mm).`;
  return null;
}
