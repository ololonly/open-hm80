# open-hm80

A browser configurator for the SikaKeyb / HEMU Castle HM80 Hall-effect keyboard (USB `c019:1234`, model `m14a`),
replacing the Windows-only HM Driver. It talks to the keyboard over its USB serial port through the Web Serial
API. React + TypeScript, no backend.

The protocol was reverse engineered by bvlthvzvr in [HM80Driver](https://github.com/bvlthvzvr/HM80Driver) (MIT).
`src/protocol` is a TypeScript port of that work and is tested against vectors produced by it.

Not affiliated with SikaKeyb, HEMU or the authors of hm-mag.

## Status

Verified against the Python reference (unit tests) and against a simulated keyboard in headless Chrome
(`e2e/`). **Not yet run on a real HM80.**

Works: connect, read model / firmware / live key travel, import and export `.hmc` profiles, per-key actuation and
rapid trigger, per-layer lighting, a few global settings, packet log.

Not ported yet: key remapping, key modes (tap/hold, rapid fire…), SOCD pairs, screen images, calibration,
custom per-key lighting, the reference driver's "Fn layer follows lighting" behaviour. Firmware flashing is
deliberately out of scope.

## Run

Needs Node 22+ and Chrome or Edge.

```powershell
npm install
npm run dev
```

Open the printed `http://localhost:5173` address. Close the official HM Driver first (tray icon included): only one
program can hold the port.

```powershell
npm test          # protocol tests
npm run build     # static build in dist/, works from any https origin
```

## How the keyboard behaves, and what this app does about it

Two properties of the HM80 protocol explain most of the trouble with the stock software:

1. **The keyboard compares the firmware version in the host's hello with its own.** On a mismatch it demands a
   firmware image, stops typing and replugs itself every ten seconds until it gets one.
2. **The keyboard never reports its per-key settings.** The host sends a CRC-32 per layer, and the keyboard
   downloads every layer that differs. Whatever profile the host holds overwrites the keyboard.

So the app is built around not doing either by accident:

- Connecting only **listens**. In that mode `Host` parses packets and can not produce a reply.
- **Syncing** is an explicit step. It needs three consistent heartbeats from model `m14a`, a profile you chose,
  and a confirmation if that profile is the factory default or the firmware version is unverified.
- The hello always echoes the version the keyboard itself reported, pinned when syncing starts. If a later
  heartbeat reports another version or model, the app goes silent for that connection instead of echoing it.
- Firmware requests (`0x14` / `0x15`) are never answered, and seeing one stops all replies.
- The app does not sync by itself after a reconnect.

## Layout

```
src/protocol   pure protocol code: packets, CRC, .hmc profile, host state machine (no DOM)
src/serial     Web Serial transport
src/session    port + host + profile, published as snapshots for React
src/ui         components
tests          vitest suite and reference vectors
scripts        gen_fixtures.py: regenerates vectors and the factory profile from the reference implementation
e2e            simulated keyboard behind a fake navigator.serial, driven with Playwright (Python)
```

Regenerating the vectors needs a checkout of HM80Driver:

```powershell
python scripts/gen_fixtures.py ..\HM80Driver\hm80\protocol.py
```

## Protocol summary

CDC-ACM serial, 32-byte packets: `[cmd][30 bytes][sum of bytes 0..30 & 0xFF]`.

| cmd | direction | meaning |
| --- | --- | --- |
| `0x01` | kb → host | heartbeat, ~33 Hz: model, firmware version, live travel of the key that moved last |
| `0x01` | host → kb | hello: firmware version (3 bytes), CRC-32 of each of the 6 layers |
| `0x14`, `0x15` | kb → host | firmware image / chunk request |
| `0x16` | both | per-layer lighting struct (5 bytes) |
| `0x17` | both | global settings block (21 bytes) |
| `0x18` | kb → host, reply | pull one 18-byte per-key record |
| `0x19` | kb → host | calibration table |
| `0x1D` | both | screen image upload |
