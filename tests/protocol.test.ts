import { describe, expect, it } from 'vitest';
import { Cmd, LAYERS, PROFILE_SIZE } from '../src/protocol/constants';
import { crc32 } from '../src/protocol/crc32';
import { Host, MIN_STABLE_HEARTBEATS } from '../src/protocol/host';
import { PacketReader, pkt, toHex } from '../src/protocol/packet';
import { Profile, ProfileFormatError, actuationProblem } from '../src/protocol/profile';
import fx from './fixtures.json';

/** Fixtures come from the Python reference implementation (scripts/gen_fixtures.py). */
const hex = (s: string) => Uint8Array.from(s.match(/../g) ?? [], (b) => parseInt(b, 16));
const plain = (b: Uint8Array) => toHex(b).replaceAll(' ', '');

const heartbeat = (fw: [number, number, number], model = 'm14a') => {
  const body = new Uint8Array(31);
  body[0] = Cmd.Heartbeat;
  body.set(new TextEncoder().encode(model), 1);
  body.set(fw, 6);
  body[10] = 0xff;
  return pkt(body);
};

const activeHost = (profile = Profile.factory(), fw: [number, number, number] = [2, 5, 7]) => {
  const host = new Host();
  for (let i = 0; i < MIN_STABLE_HEARTBEATS; i++) host.handle(heartbeat(fw));
  host.activate(profile);
  return host;
};

describe('crc32', () => {
  it('matches the standard check value', () => {
    expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926);
  });
});

describe('Profile', () => {
  const p = Profile.factory();

  it('parses the factory profile like the reference', () => {
    expect(p.raw.length).toBe(PROFILE_SIZE);
    expect(fx.size).toBe(PROFILE_SIZE);
    expect(p.crcs()).toEqual(fx.crcs);
    expect(Array.from({ length: LAYERS }, (_, i) => p.name(i))).toEqual(fx.names);
    expect(Array.from({ length: LAYERS }, (_, i) => plain(p.lighting(i)))).toEqual(fx.lighting);
    expect(plain(p.globals())).toBe(fx.globals);
    for (const [where, record] of Object.entries(fx.records)) {
      const [layer, key] = where.split(':').map(Number) as [number, number];
      expect(plain(p.record(layer, key))).toBe(record);
    }
  });

  it('reads record fields like the reference', () => {
    const f = fx.fields_0_47;
    for (const field of ['travel', 'init', 'press', 'release', 'mode', 'count', 'time'] as const) {
      expect(p.get(0, 47, field)).toBe(f[field]);
    }
    expect(plain(p.action(0, 47))).toBe(f.action);
    expect(plain(p.action(0, 47, 'action2'))).toBe(f.action2);
  });

  it('edits fields, names and lighting like the reference', async () => {
    const e = p.clone();
    e.set(1, 32, 'press', 15);
    e.set(1, 32, 'release', 12);
    e.set(1, 32, 'init', 5);
    e.setName(3, 'Игры ⌨');
    e.setLighting(2, Uint8Array.of(0x93, 10, 200, 128, 60));
    expect(e.crcs()).toEqual(fx.edited_crcs);
    expect(e.name(3)).toBe(fx.edited_name3);
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', e.raw as BufferSource));
    expect(plain(digest)).toBe(fx.edited_raw_sha);
    expect(p.crcs()).toEqual(fx.crcs); // the original is untouched
  });

  it('round-trips through the .hmc format', () => {
    const e = p.clone();
    e.set(0, 0, 'press', 42);
    expect(Profile.fromHmc(e.toHmc()).equals(e)).toBe(true);
  });

  it('never splits a multi-byte character when a name is too long', () => {
    const e = p.clone();
    e.setName(0, 'я'.repeat(40)); // 80 bytes of UTF-8, the field holds 60
    expect(e.name(0)).toBe('я'.repeat(30));
  });

  it('rejects files that are not HM80 profiles', () => {
    expect(() => Profile.fromHmc(new Uint8Array(100))).toThrow(ProfileFormatError);
    expect(() => Profile.fromHmc(new Uint8Array(2))).toThrow(ProfileFormatError);
  });

  it('refuses out-of-range values and keys', () => {
    const e = p.clone();
    expect(() => e.set(0, 0, 'init', 256)).toThrow(RangeError);
    expect(() => e.set(0, 0, 'press', -1)).toThrow(RangeError);
    expect(() => e.record(6, 0)).toThrow(RangeError);
  });
});

describe('actuationProblem', () => {
  it('applies the reference limits', () => {
    expect(actuationProblem({ init: 0, press: 200, release: 200 }, 330)).toBeNull();
    expect(actuationProblem({ init: 10, press: 2, release: 4 }, 330)).toBeNull();
    expect(actuationProblem({ init: 0, press: 5, release: 5 }, 330)).toMatch(/at least/);
    expect(actuationProblem({ init: 200, press: 200, release: 10 }, 330)).toMatch(/deeper/);
    expect(actuationProblem({ init: 0, press: 100, release: 400 }, 330)).toMatch(/Reset/);
  });
});

describe('packets', () => {
  it('builds packets like the reference', () => {
    const host = activeHost();
    // The reference host has no lighting state of its own; it sends the profile's.
    const p = Profile.factory();
    for (let i = 0; i < LAYERS; i++) host.handle(pkt([Cmd.Lighting, i, ...p.lighting(i)]));
    host.handle(pkt([Cmd.Globals, ...p.globals()]));
    expect(host.ready).toBe(true);
    expect(host.lightingPackets().map(plain)).toEqual(fx.lighting_packets);
    expect(plain(host.globalsPacket())).toBe(fx.globals_packet);
  });

  it('builds setting packets only while active', () => {
    const host = activeHost();
    const p = Profile.factory();
    for (let i = 0; i < LAYERS; i++) host.handle(pkt([Cmd.Lighting, i, ...p.lighting(i)]));
    host.handle(pkt([Cmd.Globals, ...p.globals()]));
    host.handle(pkt([Cmd.FirmwareRequest]));
    expect(() => host.lightingPackets()).toThrow(/active/);
    expect(() => host.globalsPacket()).toThrow(/active/);
  });

  it('rejects oversized bodies', () => {
    expect(() => pkt(new Uint8Array(32))).toThrow(RangeError);
  });
});

describe('PacketReader', () => {
  const a = hex(fx.heartbeat);
  const b = hex(fx.pull);

  it('frames packets across arbitrary chunk boundaries', () => {
    const reader = new PacketReader();
    const stream = Uint8Array.of(...a, ...b, ...a);
    const out = [reader.push(stream.subarray(0, 7)), reader.push(stream.subarray(7, 50)), reader.push(stream.subarray(50))];
    expect(out.flat().map(plain)).toEqual([fx.heartbeat, fx.pull, fx.heartbeat]);
    expect(reader.desyncs).toBe(0);
  });

  it('realigns after joining mid-packet', () => {
    const reader = new PacketReader();
    const out = reader.push(Uint8Array.of(...a.subarray(13), ...b, ...a));
    expect(out.map(plain).slice(-2)).toEqual([fx.pull, fx.heartbeat]);
    expect(reader.desyncs).toBeGreaterThan(0);
  });
});

describe('Host', () => {
  it('answers a heartbeat and a record pull like the reference', () => {
    const host = activeHost();
    const replies = host.handle(hex(fx.heartbeat));
    expect(replies.map(plain)).toEqual([fx.hello_reply]);
    const [key, triggered, depth, deepest] = fx.realtime as [number, boolean, number, number];
    expect(host.realtime).toEqual({ key, triggered, depthUm: depth, deepestUm: deepest, releaseAtUm: fx.release_at });
    expect(host.handle(hex(fx.pull)).map(plain)).toEqual([fx.pull_reply]);
    expect(host.pulled).toBe(1);
  });

  it('never replies in listen mode', () => {
    const host = new Host();
    const packets = [hex(fx.heartbeat), hex(fx.pull), pkt([Cmd.FirmwareRequest]), pkt([Cmd.Lighting, 0, 1, 2, 3, 4, 5])];
    for (let round = 0; round < 5; round++) {
      for (const p of packets) expect(host.handle(p)).toEqual([]);
    }
    expect(host.firmware).toEqual([2, 5, 7]);
    expect(host.mode).toBe('listen');
  });

  it('echoes whatever firmware version the keyboard reports', () => {
    for (const fw of [[2, 5, 3], [2, 5, 9], [9, 9, 9]] as [number, number, number][]) {
      const host = activeHost(Profile.factory(), fw);
      const [reply] = host.handle(heartbeat(fw));
      expect(Array.from(reply!.subarray(1, 4))).toEqual(fw);
    }
  });

  it('refuses to activate before consistent heartbeats from an HM80', () => {
    const host = new Host();
    expect(() => host.activate(Profile.factory())).toThrow(/heartbeat/);
    host.handle(heartbeat([2, 5, 7]));
    host.handle(heartbeat([2, 5, 9])); // version flips: the count starts over
    host.handle(heartbeat([2, 5, 9]));
    expect(() => host.activate(Profile.factory())).toThrow(/consistent/);
    const other = new Host();
    for (let i = 0; i < 5; i++) other.handle(heartbeat([2, 5, 7], 'm66a'));
    expect(() => other.activate(Profile.factory())).toThrow(/model/);
  });

  it('never answers a firmware request and stays silent afterwards', () => {
    const host = activeHost();
    expect(host.handle(pkt([Cmd.FirmwareRequest, 0x6d, 0x31, 0x34, 0x61]))).toEqual([]);
    expect(host.halt).toBe('firmware-request');
    expect(host.handle(heartbeat([2, 5, 7]))).toEqual([]);
    expect(host.handle(hex(fx.pull))).toEqual([]);
    expect(host.handle(pkt([Cmd.FirmwareChunk, 0, 0, 0, 0, 25]))).toEqual([]);
    expect(() => host.activate(Profile.factory())).toThrow(/firmware/);
  });

  it('stops for good if the reported firmware changes while active', () => {
    const host = activeHost();
    expect(host.handle(heartbeat([2, 5, 9]))).toEqual([]);
    expect(host.halt).toBe('identity-changed');
    expect(host.handle(heartbeat([2, 5, 7]))).toEqual([]);
  });

  it('ignores record pulls outside the table', () => {
    const host = activeHost();
    expect(host.handle(pkt([Cmd.PullRecord, 6, 0]))).toEqual([]);
    expect(host.handle(pkt([Cmd.PullRecord, 0, 110]))).toEqual([]);
  });

  it('picks up profile edits in the next hello', () => {
    const host = activeHost();
    const before = host.handle(heartbeat([2, 5, 7]))[0]!;
    const edited = Profile.factory();
    edited.set(0, 47, 'press', 20);
    host.setProfile(edited);
    const after = host.handle(heartbeat([2, 5, 7]))[0]!;
    expect(plain(after.subarray(4, 8))).not.toBe(plain(before.subarray(4, 8))); // layer 0 CRC changed
    expect(plain(after.subarray(8, 28))).toBe(plain(before.subarray(8, 28))); // the others did not
  });
});
