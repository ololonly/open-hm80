# open-hm80

An open replacement for the HM Driver of the SikaKeyb / HEMU Castle HM80 Hall-effect keyboard
(USB `c019:1234`, model `m14a`).

The protocol was reverse engineered by bvlthvzvr in [HM80Driver](https://github.com/bvlthvzvr/HM80Driver) (MIT).
This repository ports that work and is tested against vectors produced by it.

Not affiliated with SikaKeyb, HEMU or the authors of hm-mag.

## What is here

| Part | State |
| --- | --- |
| `crates/hm80-core` | Rust library: packets, `.hmc` profiles, host state machine. No I/O. Tested against the reference. |
| `crates/hm80-serial` | Listen-only serial transport: finds the HM80's port and feeds it to `hm80-core`. Tested on a real HM80 (firmware 2.5.9, Windows 11). |
| `src/` | Web Serial prototype (React + TypeScript). Works on a real HM80 with firmware 2.5.9. |
| `src-tauri` | Desktop app (Tauri 2), listen-only so far: the Rust core holds the port and shows model, firmware and live key travel in the React UI. Not yet tested on hardware. Planned: syncing, tray, autostart. |

The prototype can: connect, read model / firmware / live key travel, import and export `.hmc` profiles, edit
per-key actuation and rapid trigger, per-layer lighting and a few global settings, and show a packet log.

Not ported yet: key remapping, key modes (tap/hold, rapid fire…), SOCD pairs, screen images, calibration,
custom per-key lighting, the reference driver's "Fn layer follows lighting" behaviour. Firmware flashing is
deliberately out of scope.

## Run the web prototype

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

## Run the desktop app

Listen-only for now: it reads what the keyboard reports and never writes to it. Close the official HM Driver
first, tray icon included. Needs Node 22+ and Rust; WebView2 ships with Windows 11.

```powershell
npm install
npm run tauri dev
```

It finds the keyboard by itself and reconnects when it replugs.

## Test the Rust core

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
```

Listen to a connected keyboard (never writes to it; close HM Driver first). It asserts DTR, without which the
keyboard stays silent. `--seconds N` exits after N seconds.

```powershell
cargo run -p hm80-serial --example listen -- --seconds 30
```

## How the keyboard behaves, and what this app does about it

Two properties of the HM80 protocol explain most of the trouble with the stock software:

1. **The keyboard compares the firmware version in the host's hello with its own.** On a mismatch it demands a
   firmware image, stops typing and replugs itself every ten seconds until it gets one.
2. **The keyboard never reports its per-key settings.** The host sends a CRC-32 per layer, and the keyboard
   downloads every layer that differs. Whatever profile the host holds overwrites the keyboard.

So both implementations are built around not doing either by accident:

- Connecting only **listens**. In that mode `Host` parses packets and can not produce a reply.
- **Syncing** is an explicit step. It needs three consistent heartbeats from model `m14a`, a profile you chose,
  and a confirmation if that profile is the factory default or the firmware version is unverified.
- The hello always echoes the version the keyboard itself reported, pinned when syncing starts. If a later
  heartbeat reports another version or model, the app goes silent for that connection instead of echoing it.
- Firmware requests (`0x14` / `0x15`) are never answered, and seeing one stops all replies.
- The web prototype does not sync by itself after a reconnect.

## Layout

```
crates/hm80-core   Rust protocol core (no I/O), the future backend of the desktop app
crates/hm80-serial listen-only serial port transport for hm80-core
src-tauri          desktop app: the core on its own thread, publishing snapshots to the React UI
src/protocol       the same protocol in TypeScript, used by the web prototype
src/serial         Web Serial transport
src/session        port + host + profile, published as snapshots for React
src/ui             components
tests              vitest suite and the reference vectors shared by both implementations
scripts            gen_fixtures.py: regenerates the vectors and the factory profile from the reference
e2e                simulated keyboard behind a fake navigator.serial, driven with Playwright (Python)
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
