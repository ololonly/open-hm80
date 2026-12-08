"""Generate the factory profile (binary) and cross-check fixtures from the reference implementation, for the
Rust core's tests. Run from the repository root.

Usage: python3 -I scripts/gen_fixtures.py <path-to-HM80Driver/hm80/protocol.py>
The reference file is loaded by path; nothing is imported from the current directory. gui.py, next to it, is only
parsed for constants (it imports PySide6), never imported or executed.
"""
import ast
import importlib.util
import json
import os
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

# Constants that live only in gui.py, which imports PySide6: read from its syntax tree, never imported or executed.
gui_path = os.path.join(os.path.dirname(sys.argv[1]), 'gui.py')
with open(gui_path, encoding='utf-8') as f:
    gui = {}
    for node in ast.walk(ast.parse(f.read(), gui_path)):
        if isinstance(node, ast.Assign) and len(node.targets) == 1:
            target = ast.unparse(node.targets[0])
            if target in ('KEY_MODES', 'NO_ACTION'):
                gui[target] = ast.literal_eval(node.value)
            elif target == 'MEDIA_KEYS':          # (action, name, icon, Qt icon): only the first two are literals
                gui[target] = [[ast.literal_eval(e.elts[0]).hex(), ast.literal_eval(e.elts[1])] for e in node.value.elts]
            elif target in ('self.count', 'self.time'):     # the spin boxes of the Modes tab
                gui[target] = [ast.literal_eval(k.value) for k in node.value.keywords if k.arg in ('minimum', 'maximum')]

# Key bindings edited the way gui.py's assign_key and apply_mode do (they set only the fields the mode uses).
binding_edits = [
    (2, 47, {'mode': 0, 'action': b'\x02\x02\xff', 'action2': b'\x00\xff\xff'}),
    (1, 47, {'mode': 0, 'action': b'\x00\x04\xff', 'action2': b'\x00\xff\xff'}),
    (2, 48, {'mode': 1, 'action': b'\x00\x16\xff', 'action2': b'\x00\x29\xff', 'time': 200 | ref.JITTER}),
    (3, 10, {'mode': 2, 'action': b'\x00\x43\xff', 'action2': b'\x00\x29\xff', 'time': 300}),
    (3, 11, {'mode': 3, 'action': b'\x00\x44\xff', 'action2': b'\x00\xff\xff', 'count': 5, 'time': 50 | ref.JITTER}),
    (4, 20, {'mode': 4, 'action': b'\x00\x23\xff', 'action2': b'\x00\xff\xff', 'time': 5}),
    (4, 21, {'mode': 6, 'action': b'\x00\x24\xff', 'action2': b'\x00\x25\xff', 'count': 1000}),
    (5, 0, {'mode': 0, 'action': b'\x07\x01\xff', 'action2': b'\x00\xff\xff'}),
]
bound = p.copy()
for layer, key, fields in binding_edits:
    for field, value in fields.items():
        bound.set(layer, key, field, value)
bound_host = ref.Host(bound)
layer_file = p.export_layer(0)


def parses_with_mode(mode):
    data = dict(layer_file, keys=list(layer_file['keys']))
    data['keys'][0] = data['keys'][0][:14] + f'{mode:02x}' + data['keys'][0][16:]
    try:
        ref.Profile.parse_layer(data)
        return True
    except ValueError:
        return False


fx.update({
    'actions': ref.ACTIONS,
    'function_groups': [[kind, list(codes)] for _, kind, codes in ref.FUNCTION_GROUPS],
    'media_keys': gui['MEDIA_KEYS'],
    'no_action': gui['NO_ACTION'].hex(),
    'key_modes': {m: list(spec[1:6]) for m, spec in gui['KEY_MODES'].items()},
    'count_range': gui['self.count'],
    'time_range': gui['self.time'],
    'jitter': ref.JITTER,
    'factory_actions': [[p.get(l, k, 'action').hex() for k in range(ref.NKEYS)] for l in range(ref.LAYERS)],
    'binding_edits': [[l, k, {f: (v.hex() if isinstance(v, bytes) else v) for f, v in fields.items()}]
                      for l, k, fields in binding_edits],
    'binding_crcs': bound.crcs(),
    'binding_raw_sha': __import__('hashlib').sha256(bytes(bound.b)).hexdigest(),
    'binding_pull_replies': [bound_host.feed(ref.pkt(bytes([0x18, l, k])))[0].hex() for l, k, _ in binding_edits],
    'parse_layer_modes': [m for m in range(256) if parses_with_mode(m)],
})
# Screen files (protocol.py:280-292). The reference's screen_file takes RGB565 pixels; its RGBA conversion lives in
# gui.py (Qt's Format_RGB16, gui.py:125-134), so the conversion below is hand-made: the top bits of each channel,
# little-endian, then the alpha byte when there is one.
def rgb565(rgba, alpha):
    out = bytearray()
    for i in range(0, len(rgba), 4):
        r, g, b, a = rgba[i:i + 4]
        out += struct.pack('<H', (r >> 3) << 11 | (g >> 2) << 5 | b >> 3)
        if alpha:
            out.append(a)
    return bytes(out)


screen_cases = [
    ('user.bmp', 1, 1, False, bytes((0xff, 0x80, 0x01, 0xff))),
    ('user.png', 1, 1, True, bytes((0x12, 0x34, 0x56, 0x78))),
    ('user.jpg', 2, 2, False, bytes(range(16))),
    ('user.png', 2, 2, True, bytes(range(200, 216))),
    ('картинка-с-длинным-именем.png', 2, 1, False, bytes((1, 2, 3, 4, 250, 251, 252, 253))),
    ('a-name-that-is-longer-than-nineteen-bytes', 1, 1, False, bytes(4)),
]
screen_files = [ref.screen_file(name, w, h, 1, 0, alpha, rgb565(rgba, alpha)) for name, w, h, alpha, rgba in screen_cases]

# A scripted upload of the 2x2 PNG file (256 bytes after padding) through the reference Host (protocol.py:429-452).
screen_host = ref.Host(p)
screen_data = screen_files[3]
screen_start = screen_host.start_screen_upload(screen_data, ref.pad256(41 + 2 * 2 * 3))
screen_exchange = []
for request in (b'', b'' + struct.pack('<IB', 0, 30), b'' + struct.pack('<IB', 24, 24),
                b'' + struct.pack('<IB', 240, 16), b''):
    packet = ref.pkt(request)
    screen_exchange.append([packet.hex(), [x.hex() for x in screen_host.feed(packet)]])
screen_cancel_host = ref.Host(p)
screen_cancel_host.start_screen_upload(screen_data, 256)

# Animated GIFs: frames back to back, one delay for all, no alpha, named user.gif (gui.py:99-140). The announced
# size is gui.py:137-138 copied by hand (gui.py imports Qt): 3 bytes a pixel for a GIF, so more than the file holds.
def gif_announce(w, h, frames):
    return ref.pad256(41 + w * h * frames * 3)


gif_cases = [
    (2, 2, 3, 100, bytes(range(48))),
    (10, 10, 3, 40, bytes((i * 7) & 0xff for i in range(10 * 10 * 4 * 3))),
]
gif_files = [ref.screen_file('user.gif', w, h, n, delay, False, rgb565(rgba, False))
             for w, h, n, delay, rgba in gif_cases]
# The 10x10 GIF's upload: the start announces 1024 bytes, the header gives the file's real 768.
gif_host = ref.Host(p)
gif_start = gif_host.start_screen_upload(gif_files[1], gif_announce(10, 10, 3))
gif_exchange = []
for request in (b'', b'' + struct.pack('<IB', 0, 24), b'' + struct.pack('<IB', 744, 24),
                b''):
    packet = ref.pkt(request)
    gif_exchange.append([packet.hex(), [x.hex() for x in gif_host.feed(packet)]])
fx.update({
    'screen_files': [[name, w, h, alpha, rgba.hex(), data.hex()]
                     for (name, w, h, alpha, rgba), data in zip(screen_cases, screen_files)],
    'screen_pad256': [[n, ref.pad256(n)] for n in (0, 1, 255, 256, 257, 41 + 240 * 135 * 3)],
    'screen_start': screen_start.hex(),
    'screen_exchange': screen_exchange,
    'screen_cancel': screen_cancel_host.cancel_screen_upload().hex(),
    'screen_max_frames': ref.SCREEN_MAX_FRAMES,
    'screen_gifs': [[w, h, n, delay, rgba.hex(), data.hex(), gif_announce(w, h, n)]
                    for (w, h, n, delay, rgba), data in zip(gif_cases, gif_files)],
    'screen_gif_start': gif_start.hex(),
    'screen_gif_exchange': gif_exchange,
})
with open('tests/fixtures.json', 'w', encoding='utf-8') as f:
    json.dump(fx, f, indent=1, ensure_ascii=False)
print('ok', fx['size'], fx['crcs'], fx['names'], fx['fields_0_47'], fx['lighting'], fx['globals'])
