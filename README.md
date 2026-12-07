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
| `crates/hm80-serial` | Serial transport: finds the HM80's port and feeds it to `hm80-core`. `listen` only reads (tested on a real HM80, firmware 2.5.9, Windows 11); `serve` also writes the packets the `Host` builds (not yet tested on hardware). |
| `src/` | Web Serial prototype (React + TypeScript). Works on a real HM80 with firmware 2.5.9. |
| `src-tauri` | Desktop app (Tauri 2): the Rust core holds the port, the profile file and the pairing, and syncs by itself once paired. Lives in the tray, single instance, optional start with Windows. Listening was tested on hardware; pairing and syncing not yet. |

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

Close the official HM Driver first, tray icon included. Needs Node 22+ and Rust; WebView2 ships with Windows 11.

```powershell
npm install
npm run tauri dev
```

It finds the keyboard by itself and reconnects when it replugs. Every connection starts by listening; there are
no Start/Stop buttons.

**Pairing.** The first time, the app only listens and asks for a profile: import the `.hmc` file of the
official driver (`Documents\config.m14.hmc`) or a backup. The import waits until you confirm the pairing, which
shows the keyboard's firmware version and warns that this profile overwrites the keyboard's per-key settings
(an unverified firmware needs an extra tick). After that the app syncs by itself on every connection, as long as:

- the profile file loads,
- its layers are the ones confirmed (the app's own edits keep the pairing up to date),
- the keyboard reports the firmware version the pairing was confirmed for,
- and that firmware is not 2.5.8, which is reported broken and never paired.

Otherwise it keeps listening and says why: not paired yet, firmware changed, profile missing or unreadable,
profile changed outside the app, broken firmware, or the connection halted after a firmware request or an
identity change. A missing or unreadable profile is never replaced by factory defaults or a backup: import one.

**Files.** `%APPDATA%\io.github.ololonly.open-hm80\` (Tauri's app data directory):

- `profile.hmc`: the master copy, in the same format the official driver and the web prototype use.
- `profile.hmc.1` … `profile.hmc.5`: backups, newest first. One is taken when an import replaces the profile and
  before the first write of each run, not on every edit.
- `pairing.json`: the confirmed firmware version and the profile's six layer CRCs.

All of them are written to a temporary file first and then renamed over the old one. If the app stops between
writing the profile and the pairing, the two no longer match and the app asks again.

**Tray.** The app lives in the system tray and keeps syncing with no window open. Closing the window destroys it
(its WebView2 processes exit) but not the app. Left-click the tray icon to open the window; the menu has Open,
Start with Windows and Quit. Quit ends the app; the keyboard keeps working on the settings it stores. The tooltip
says what the app does: syncing, listening, needs attention, broken firmware or halted (listening only), port
busy (close HM Driver), or keyboard not connected. When a decision is needed (not paired, firmware changed, profile
missing, unreadable or changed outside the app) and no window is open, the app opens it once; it does not reopen
it for the same reason after you close it.

**One instance.** Starting the app again only brings the running instance's window forward; the second process
exits before it touches the port or the files.

**Start with Windows.** Off by default; toggle it in the tray menu. It adds the value `open-hm80` under
`HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` (always the current user's hive, even if the
app runs as administrator), the command line being the app's path with `--autostart`, and marks it enabled under
`...\CurrentVersion\Explorer\StartupApproved\Run`. It is listed in Task Manager → Startup apps; disabling it there
also unticks the menu item. With `--autostart` the app starts in the tray without a window.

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

## Releases

The Windows installer (`open-hm80_<version>_x64-setup.exe`) is attached to each
[GitHub release](https://github.com/ololonly/open-hm80/releases). It installs for the current user only, without
administrator rights. It is not code-signed, so SmartScreen warns "Windows protected your PC" on first run:
choose "More info", then "Run anyway". WebView2 ships with Windows 11; on a system without it the installer
downloads it.

Releases are made by [release-please](https://github.com/googleapis/release-please): every push to `main` updates
an open release PR with the next version and the changelog (`CHANGELOG.md`), computed from the commit messages.
Merging that PR tags `v<version>`, creates the release and builds and attaches the installer. Never bump versions
by hand.

So every commit, and every PR title, follows [Conventional Commits](https://www.conventionalcommits.org/):
`feat:`, `fix:`, `perf:`, `docs:`, `refactor:`, `test:`, `ci:`, `chore:`; `!` after the type or a
`BREAKING CHANGE:` footer marks a breaking change. PRs are merged with merge commits, so every branch commit lands
on `main`. While the version is 0.x, `feat` and breaking changes bump the minor version and `fix` and `perf` the
patch version; other types do not make a release on their own.

To test the installer build without a release, run the Release workflow by hand (Actions → Release → Run
workflow); the installer is attached to the run as an artifact.

## How the keyboard behaves, and what this app does about it

Two properties of the HM80 protocol explain most of the trouble with the stock software:

1. **The keyboard compares the firmware version in the host's hello with its own.** On a mismatch it demands a
   firmware image, stops typing and replugs itself every ten seconds until it gets one.
2. **The keyboard never reports its per-key settings.** The host sends a CRC-32 per layer, and the keyboard
   downloads every layer that differs. Whatever profile the host holds overwrites the keyboard.

So both implementations are built around not doing either by accident:

- Connecting only **listens**. In that mode `Host` parses packets and can not produce a reply.
- **Syncing** is an explicit step. It needs three consistent heartbeats from model `m14a` and a profile you chose.
  The web prototype asks each time (and once more for the factory default or an unverified firmware); the desktop
  app asks once, when pairing, and then only syncs while the profile and firmware match what you confirmed.
- The hello always echoes the version the keyboard itself reported, pinned when syncing starts. If a later
  heartbeat reports another version or model, the app goes silent for that connection instead of echoing it.
- Firmware requests (`0x14` / `0x15`) are never answered, and seeing one stops all replies.
- The web prototype does not sync by itself after a reconnect. The desktop app has no factory profile at all.

## Layout

```
crates/hm80-core   Rust protocol core (no I/O), the future backend of the desktop app
crates/hm80-serial serial port transport for hm80-core: listen (read-only) and serve (writes what Host builds)
src-tauri          desktop app: the core on its own thread (profile store, pairing, sync), publishing snapshots
                   to the React UI
src/protocol       the same protocol in TypeScript, used by the web prototype
src/serial         Web Serial transport
src/session        the Session interface: the browser's (port + host + profile) and the desktop app's (core)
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
