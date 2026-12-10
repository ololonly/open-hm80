# Rasterise the icon SVGs with headless Edge and write the PNGs and icon.ico. Usage: python scripts/render_icons.py src-tauri/icons <a temporary folder>
import base64, json, re, struct, subprocess, sys, pathlib
icons, work = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
jobs = [  # (output name, svg, size)
    ("32x32.png", "icon-32.svg", 32), ("128x128.png", "icon.svg", 128),
    ("ico16", "icon-16.svg", 16), ("ico24", "icon-16.svg", 24), ("ico32", "icon-32.svg", 32),
    ("ico48", "icon.svg", 48), ("ico256", "icon.svg", 256), ("big1024", "icon.svg", 1024),
] + [(f"tray/{n}.png", f"tray/{n}.svg", 32) for n in ("syncing", "listening", "attention", "stopped", "offline")]
items = [{"name": n, "svg": (icons / s).read_text(), "size": z} for n, s, z in jobs]
html = work / "render.html"
html.write_text("""<!doctype html><body><script>
const items = %s;
Promise.all(items.map(it => new Promise(ok => {
  const img = new Image();
  img.onload = () => { const c = document.createElement('canvas'); c.width = c.height = it.size;
    c.getContext('2d').drawImage(img, 0, 0, it.size, it.size);
    const p = document.createElement('pre'); p.dataset.name = it.name; p.textContent = c.toDataURL('image/png');
    document.body.append(p); ok(); };
  img.src = 'data:image/svg+xml;base64,' + btoa(it.svg);
})));
</script></body>""" % json.dumps(items))
dom = subprocess.run([EDGE, "--headless", "--disable-gpu", "--virtual-time-budget=5000", "--dump-dom", html.as_uri()],
                     capture_output=True, text=True).stdout
pngs = {m[0]: base64.b64decode(m[1]) for m in re.findall(r'<pre data-name="([^"]+)">data:image/png;base64,([^<]+)</pre>', dom)}
assert len(pngs) == len(jobs), (len(pngs), dom[:500])
for name, data in pngs.items():
    (icons / name if name.endswith(".png") else work / f"{name}.png").write_bytes(data)
entries = [(16, pngs["ico16"]), (24, pngs["ico24"]), (32, pngs["ico32"]), (48, pngs["ico48"]), (256, pngs["ico256"])]
out, offset = struct.pack("<HHH", 0, 1, len(entries)), 6 + 16 * len(entries)
for size, data in entries:
    out += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset); offset += len(data)
(icons / "icon.ico").write_bytes(out + b"".join(d for _, d in entries))
print("ok", sorted(pngs))
