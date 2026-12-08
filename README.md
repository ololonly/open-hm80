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
| `src-tauri` | Desktop app (Tauri 2): the Rust core holds the port, the profile file and the pairing, and syncs by itself once paired. Lives in the tray, single instance, optional start with Windows. Listening was tested on hardware; pairing and syncing not yet. |
| `src/` | The desktop app's window (React + TypeScript). It runs only inside the app and gets everything from the Rust core. |

The app can: read model / firmware / live key travel, import and export `.hmc` profiles, edit per-key actuation
and rapid trigger, per-layer lighting and a few global settings, and remap keys per layer (Keys section: another key,
a media, navigation, lighting, layer or screen-page function, or nothing; or back to the default). It refuses any
edit that would take the last Fn key off one of layers 1-5, since the Fn layer could then no longer be reached.
The Keys section also sets key modes per layer: Press/Release, Short/Long (tap/hold), N Rapid fire, Rapid fire and
Light/Heavy. Layer and Fn keys stay plain keys, and a mode cannot send a layer function. Key modes are verified on
hardware. Press/Release, N Rapid fire and Rapid fire also have a "Random 1–5 ms delay" option (not yet verified
on hardware). The SOCD section sets two SOCD pairs on each of layers 1-3 (while both keys are held, the last one pressed
wins), and clicking a layer tab while syncing also switches the keyboard to that layer (not the Fn tab). Both are
verified on hardware. The Calibration section shows the calibration table the keyboard sends on every connection (status,
rest and bottom per key; verified on hardware), and can run a calibration: Start, press each key slowly to the
bottom, then Stop and save. Running calibration is verified on hardware. The Screen section uploads a still image (PNG,
JPG or BMP) or an animated GIF (up to 120 frames, one delay for all), scaled down to fit 240×135, to the keyboard's
screen, with a preview, the reference driver's time estimate, a progress bar and Cancel; the keyboard erases its stored
image first. Screen upload of still images and animated GIFs is verified on hardware.

The window has a header and two columns. The header shows a status pill (Syncing, Listening only, Not connected,
Port busy, Calibrating, Uploading image, Wants firmware, Stopped) with a line saying why, Import .hmc… and Export
backup…, and an "i" button whose Details list the model, firmware, port, heartbeat and firmware-request counters,
where the profile lives, the app version and Check for updates. Below it the sections come in three groups: Selected
keys (Actuation, Keys, SOCD), Layer (Lighting) and Whole keyboard (Calibration, Screen); while calibrating or
uploading an image the other sections and Import are dimmed. The left column holds the layer bar (a teal dot marks
the keyboard's layer), the keyboard, the selection and the live travel of the last key pressed; the right one is the
inspector, whose fixed footer keeps a result line (teal applied, amber refused) above the buttons. This layout is not
yet verified on screen.

Not ported yet: custom per-key lighting, the reference driver's "Fn layer follows lighting" behaviour. Firmware flashing is
deliberately out of scope.

## Run the desktop app

Close the official HM Driver first, tray icon included. Needs Node 22+ and Rust; WebView2 ships with Windows 11.

```powershell
npm install
npm run tauri dev
```

It finds the keyboard by itself and reconnects when it replugs. Every connection starts by listening; there are
no Start/Stop buttons. The window only works inside the app: opening the Vite dev address in a browser just says so.

```powershell
npm test          # UI tests
npm run build     # the window's static build in dist/, which the app embeds
```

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

- `profile.hmc`: the master copy, in the same format the official driver uses.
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

**Updates.** About 30 seconds after it starts and then every 6 hours, the installed app fetches
`https://github.com/ololonly/open-hm80/releases/latest/download/latest.json`; "Check for updates…" in the tray menu
or in the window's Details checks at once. GitHub is the only server the app contacts (that file, and the installer when you choose Install),
with a plain request that carries no data about you or the keyboard. When a newer
version is out, the app asks first: Install or Later. Install downloads the installer from the GitHub release, checks
its signature against the public key built into the app, and runs it without questions (a progress bar, no
administrator rights); the app exits, which closes the keyboard's port, and the installer starts the new version.
Syncing pauses for those seconds; the keyboard keeps working on the settings it stores. The window reopens only if it
was open when the update was found. Later is not asked again for the same version until the app restarts or you
check by hand. A failed background check (offline, no release file yet, a bad signature) changes nothing and says
nothing; a check you started shows the error. Installing is refused while an imported profile waits for
confirmation. Development builds never update.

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

**Update signing.** Next to the installer each release carries `open-hm80_<version>_x64-setup.exe.sig` and
`latest.json`, which the installed apps read. The `.sig` is a minisign signature made with the updater key pair, not
Windows code signing: the installer stays unsigned for SmartScreen. The public key is in `src-tauri/tauri.conf.json`
(`plugins.updater.pubkey`); the private key (no password) is the repository secret `TAURI_SIGNING_PRIVATE_KEY`.
Without that secret the release build fails; a manual run without it (on a fork) builds the installer without a
signature. Keep a safe copy of the private key: an installed app only accepts updates signed with it, so if it is lost,
every installed copy has to be updated once by hand to a version with a new public key.

v0.2.0 and older have no updater: install the first version with updates by hand once.

## How the keyboard behaves, and what this app does about it

Two properties of the HM80 protocol explain most of the trouble with the stock software:

1. **The keyboard compares the firmware version in the host's hello with its own.** On a mismatch it demands a
   firmware image, stops typing and replugs itself every ten seconds until it gets one.
2. **The keyboard never reports its per-key settings.** The host sends a CRC-32 per layer, and the keyboard
   downloads every layer that differs. Whatever profile the host holds overwrites the keyboard.

So the app is built around not doing either by accident:

- Connecting only **listens**. In that mode `Host` parses packets and can not produce a reply.
- **Syncing** is an explicit step. It needs three consistent heartbeats from model `m14a` and a profile you chose.
  The app asks once, when pairing (with an extra tick for an unverified firmware), and then only syncs while the
  profile and firmware match what you confirmed.
- The hello always echoes the version the keyboard itself reported, pinned when syncing starts. If a later
  heartbeat reports another version or model, the app goes silent for that connection instead of echoing it.
- Firmware requests (`0x14` / `0x15`) are never answered, and seeing one stops all replies.
- The app has no factory profile at all.

## Layout

```
crates/hm80-core   Rust protocol core (no I/O): packets, profiles, the host state machine
crates/hm80-serial serial port transport for hm80-core: listen (read-only) and serve (writes what Host builds)
src-tauri          desktop app: the core on its own thread (profile store, pairing, sync), publishing snapshots
                   to the React UI
src/session        the window's session: follows the core's snapshots and forwards actions as commands
src/ui             components, the keyboard's drawing geometry and small display helpers
tests              vitest suite, and the reference vectors the Rust tests use (fixtures.json)
scripts            gen_fixtures.py: regenerates the vectors and the factory profile fixture from the reference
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
| `0x19` | kb → host | calibration table, 5 keys a packet; `0xFE` in byte 7: one key just measured |
| `0x19` | host → kb | `19 01` start calibration, `19 00` stop and save; `19 02` (factory reset) is never sent |
| `0x1D` | host → kb | screen upload: `1D 02 <u32 size>` start, `1D 03 <name> <u32 length>` file header, `1D 04 <u32 offset> <u8 n> <data>` chunk (n ≤ 24), `1D 07` end, `1D 06` cancel |
| `0x1D` | kb → host | screen upload: `1D 01` ready, `1D 03 <u32 offset> <u8 n>` chunk request, `1D 05` file done |
