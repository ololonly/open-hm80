"""Generate the factory profile (binary) and cross-check fixtures from the reference implementation, for the
Rust core's tests. Run from the repository root.

Usage: python3 -I scripts/gen_fixtures.py <path-to-HM80Driver/hm80/protocol.py>
The reference file is loaded by path; nothing is imported from the current directory.
"""
import importlib.util
import json
import struct
import sys

spec = importlib.util.spec_from_file_location('ref_protocol', sys.argv[1])
ref = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ref)

# The factory profile, for the Rust core's tests (include_bytes!).
with open('crates/hm80-core/assets/factory.m14.hmc', 'wb') as f:
    f.write(ref.FACTORY_HMC)

p = ref.Profile.factory()
host = ref.Host(p)
hb = bytearray(31)
hb[0] = 0x01
hb[1:5] = b'm14a'
hb[6:9] = bytes((2, 5, 7))
hb[10] = 47                      # key index
hb[11] = 1                       # triggered
struct.pack_into('<h', hb, 12, 1234)
struct.pack_into('<h', hb, 14, 800)
struct.pack_into('<h', hb, 16, 2100)
heartbeat = ref.pkt(bytes(hb))
replies = host.feed(heartbeat)
pull = ref.pkt(bytes([0x18, 2, 47]))
pull_reply = host.feed(pull)

edited = p.copy()
edited.set(1, 32, 'press', 15)
edited.set(1, 32, 'release', 12)
edited.set(1, 32, 'init', 5)
edited.set_name(3, 'Игры ⌨')
edited.set_lighting(2, bytes((0x93, 10, 200, 128, 60)))

fx = {
    'size': len(p.b),
    'crcs': p.crcs(),
    'names': [p.name(i) for i in range(ref.LAYERS)],
    'records': {f'{l}:{k}': p.record(l, k).hex() for l, k in ((0, 0), (0, 47), (1, 32), (5, 83), (2, 75))},
    'fields_0_47': {f: (v.hex() if isinstance(v := p.get(0, 47, f), bytes) else v) for f in ref.FIELDS},
    'lighting': [bytes(p.lighting(i)).hex() for i in range(ref.LAYERS)],
    'globals': bytes(p.globals()).hex(),
    'heartbeat': heartbeat.hex(),
    'hello_reply': replies[0].hex(),
    'realtime': list(host.realtime),
    'release_at': host.release_at,
    'pull': pull.hex(),
    'pull_reply': pull_reply[0].hex(),
    'edited_crcs': edited.crcs(),
    'edited_name3': edited.name(3),
    'edited_raw_sha': __import__('hashlib').sha256(bytes(edited.b)).hexdigest(),
    'lighting_packets': [x.hex() for x in ref.lighting_packets(p.lighting(i) for i in range(ref.LAYERS))],
    'globals_packet': ref.globals_packet(p.globals()).hex(),
}
with open('tests/fixtures.json', 'w') as f:
    json.dump(fx, f, indent=1, ensure_ascii=False)
print('ok', fx['size'], fx['crcs'], fx['names'], fx['fields_0_47'], fx['lighting'], fx['globals'])
