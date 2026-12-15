# Development

## What is here

| Part | State |
| --- | --- |
| `crates/hm80-core` | Rust library: packets, `.hmc` profiles, host state machine. No I/O. Tested against the reference. |
| `crates/hm80-serial` | Serial transport: finds the HM80's port and feeds it to `hm80-core`. `listen` only reads (tested on a real HM80, firmware 2.5.9, Windows 11); `serve` also writes the packets the `Host` builds. |
| `src-tauri` | Desktop app (Tauri 2): the Rust core holds the port, the profile file and the pairing, and syncs by itself once paired. Lives in the tray, single instance, optional start with Windows. Listening, pairing and syncing are tested on hardware. |
| `src/` | The desktop app's window (React + TypeScript). It runs only inside the app and gets everything from the Rust core. |

The app can: read model / firmware / live key travel, import and export `.hmc` profiles, edit per-key actuation
and rapid trigger, per-layer lighting and a few global settings, and remap keys per layer (Keys section: another key,
a media, navigation, lighting, layer or screen-page function, or nothing; or back to the default). It refuses any
edit that would take the last Fn key off one of layers 1-5, since the Fn layer could then no longer be reached.
The Keys section also sets key modes per layer: Press/Release, Short/Long (tap/hold), N Rapid fire, Rapid fire and
Light/Heavy. Layer and Fn keys stay plain keys, and a mode cannot send a layer function. Key modes are verified on
hardware. Press/Release, N Rapid fire and Rapid fire also have a "Random 1–5 ms delay" option (verified on
hardware: the flag is kept and cleared). The SOCD section sets two SOCD pairs on each of layers 1-3 (while both keys are held, the last one pressed
wins), and clicking a layer tab while syncing also switches the keyboard to that layer (not the Fn tab). Both are
verified on hardware. The Calibration section shows the calibration table the keyboard sends on every connection (status,
rest and bottom per key, for the key under the pointer or else the first one selected; verified on hardware), and can
run a calibration: Start, press each key slowly to the bottom, then Stop and save, with live counts of keys done,
failed and untouched. Running calibration is verified on hardware. If the keyboard is unplugged during a run, the
section says the run was not saved until the next run or connection (the window derives this from the snapshots). The
Screen section uploads a still image (PNG, JPG or BMP) or an animated GIF (up to 120 frames, one delay for all), scaled
down to fit 240×135, to the keyboard's screen, with a preview, the reference driver's time estimate, a progress bar
with the elapsed time and the seconds since the keyboard last asked for data, Cancel upload, and how the upload ended;
the keyboard erases its stored image first, and closing the window or quitting cancels the upload. Screen upload of
still images and animated GIFs is verified on hardware; the redone Calibration and Screen panels are not yet verified
on screen.

The window has a header and two columns. The header shows a status pill (Syncing, Listening only, Not connected,
Port busy, Calibrating, Uploading image, Wants firmware, Stopped) with a line saying why, Import .hmc… and Export
backup…, and an "i" button whose Details list the model, firmware, port, heartbeat and firmware-request counters,
where the profile lives, and the app version (update checks live in the tray menu). Below it the sections come in three groups: Selected
keys (Actuation, Keys, SOCD), Layer (Lighting) and Whole keyboard (Calibration, Screen); while calibrating or
uploading an image the other sections and Import are dimmed. The left column holds the layer bar (a teal dot marks
the keyboard's layer), the keyboard (which shows what the open section is about: actuation depth, assignments and
key modes, SOCD pairs, calibration status, or the screen, with a legend under it), the selection and the live travel of the last key pressed; the right one is the
inspector: its header says what the selection does now ("Taps send Esc, holding sends Ctrl."), and its fixed footer
keeps a result line (teal applied, amber refused) above the buttons. In Keys one catalogue (search and group chips)
fills the active action cell of the chosen mode; keys that disagree show "Mixed" until a value is chosen. While the app
only listens, the controls stay visible but dimmed, with the reason. This layout is verified
on screen.

Not ported yet: custom per-key lighting, the reference driver's "Fn layer follows lighting" behaviour. Firmware flashing is
deliberately out of scope.

## Run from source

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

So every commit follows [Conventional Commits](https://www.conventionalcommits.org/):
`feat:`, `fix:`, `perf:`, `docs:`, `refactor:`, `test:`, `ci:`, `chore:`; `!` after the type or a
`BREAKING CHANGE:` footer marks a breaking change. PRs are merged with merge commits, so every branch commit lands
on `main`; a PR title is a plain sentence without a prefix, or the changelog entry repeats. While the version is 0.x, `feat` and breaking changes bump the minor version and `fix` and `perf` the
patch version; other types do not make a release on their own.

After the installer is published, a separate job uploads it to VirusTotal (repository secret `VT_API_KEY`, the key of a
free VirusTotal account) and adds the scan link and the SHA-256 to the release notes. If that job fails, the release is
still complete; re-run the failed job.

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
