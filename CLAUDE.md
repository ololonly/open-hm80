# open-hm80

Open replacement for the stock HM Driver of the SikaKeyb / HEMU Castle HM80 keyboard (USB `c019:1234`,
model `m14a`, CDC-ACM serial port). End goal: a Windows desktop app that lives in the tray, starts with the
system and fully replaces the stock driver.

Read `docs/how-it-works.md`, `docs/development.md`, `crates/hm80-core/src/lib.rs` and `crates/hm80-core/src/host.rs` first: they describe the
protocol and the safety model. The protocol was reverse engineered in
[HM80Driver](https://github.com/bvlthvzvr/HM80Driver) (MIT); look there for what is not ported yet (screen,
custom per-key lighting).

## Working with the user

- Reply in Russian. Code, comments, commits and PR descriptions are in English.
- The user is on Windows: give commands for PowerShell.
- One branch per PR. Never push to `main` directly.
- Large tasks: propose a plan split into PRs and wait for agreement before writing code.

## Safety rules — never relax these

Caution matters more than speed. A host mistake bricks the keyboard until reflashed or wipes its settings:

1. The keyboard compares the firmware version in the host's hello with its own. On a mismatch it demands a
   firmware image, stops typing and replugs itself every ~10 s until it gets one.
2. The keyboard never reports its per-key settings. The host sends a CRC-32 per layer and the keyboard
   downloads every layer whose CRC differs. The host's profile overwrites the keyboard.

Therefore, and not to be weakened for convenience or simpler code:

- After opening the port the host only listens. It starts answering only after explicit activation.
- The hello always carries the version the keyboard itself reported. If it changes mid-session, the host
  goes silent.
- Firmware requests (`0x14`, `0x15`) are never served. The app does not flash firmware.
- If the profile file is missing or corrupt, the app stays in listen mode and asks the user. It never
  substitutes the factory profile.

`hm80-core` already implements and tests this. New code builds on it and must not bypass it.

## Architecture decisions (settled)

- Tauri 2. A per-user tray app with autostart, not a Windows service.
- The COM port, the protocol state machine and the profile live in the Rust core, which always runs. The
  React window is created on tray click and destroyed on close (a live WebView2 would eat the memory win).
- The React UI talks to the core only through Tauri commands and events; the protocol lives in Rust alone.
- The profile is a file in `%APPDATA%`, written atomically, with rotated backups.
- No Start/Stop syncing buttons on desktop. The first connection goes through a one-time pairing (import a
  profile and confirm); after that syncing starts by itself. Confirmation is required again only if the
  firmware version changed, the profile was replaced by an import, or the profile file is missing or corrupt.
- Single instance: the port is exclusive.

## Repository state

- `src/` — the React UI of the desktop window. It runs only inside Tauri and has no protocol code: it follows the
  core's snapshots, reads the shown profile as structured data (`get_profile`) and sends commands
  (`src/session/session.ts`). Drawing geometry and display helpers live in `src/ui`. The window shell follows the
  redesign mockups (tokens in `src/styles.css`, dark only, system fonts, no network): `Header.tsx` (status pill and
  detail from `status.ts`, Import/Export, the Details popover with the app version, and the sections in
  three groups), `LayerBar.tsx`, `LiveBar.tsx`, and the inspector,
  whose panels put their result text and buttons in its fixed footer through `InspectorFooter` (`Inspector.tsx`).
  The keyboard drawing (`KeyboardView.tsx`) takes the section and shows what it is about, from pure `keyFace` in
  `board.ts` (tested): in every section the action where it is not the key's own, the changed dot and a dashed cap
  for Nothing; Actuation the mm value on every key and a heat colour on keys off the layer's most common depth; Keys
  the mode tag (`N×<count>` for N Rapid fire); SOCD a numbered pair badge; Calibration the stored status or this
  run's; Screen dimmed keys and the board's screen outlined. `BoardLegend` under it explains the marks. A mouse click
  does not focus a key (with Shift held Chromium would draw the keyboard focus ring). Seen on screen by the user.
  The inspector's header says under the scope what the selection does now (`inspectorLine` in `describe.ts`, tested);
  panels have no headings of their own. When the core would refuse every edit (`editBlock` in `status.ts`: not
  syncing, or an import waits), `Unavailable` (`Inspector.tsx`) puts the reason and, where there is one, "Review
  pairing" (back to the pairing screen) above the panel's controls, which stay in place in a disabled fieldset; footer buttons are disabled too.
  Keys (`KeysPanel.tsx`, pure logic in `keys.ts`, tested): mode select with a line on what it does, one or two action
  cells named by the mode (the active one is filled from one catalogue with search and group chips, then the next
  empty cell becomes active), count/time with their ranges, the jitter checkbox; fields the selected keys disagree on
  show "Mixed" and must be chosen before Apply; footer Apply, Plain key (assigns the first action as a plain key),
  Default (`restore_keys`). Modes the app cannot set (Cover, unknown) are shown with "Remove mode", which restores the
  default. SOCD shows two badged pair slots; on layers 4, 5 and Fn they are dimmed with "Show Layer 1". Tried by the
  user in the app on the keyboard.
  Calibration (`CalibrationPanel.tsx`): the hovered key (the board reports hovering only on this section), else the
  first selected, with its status as a tag, rest and bottom; placeholders until the table arrives; Start in the body.
  While a run is on: what to do, tiles for done / failed / untouched, failed keys by name, Stop and save in the footer.
  `calibrationLost` (`status.ts`, tested) derives in `Session` "the run was lost to an unplug" from two snapshots in a
  row (a run on, then disconnected) and keeps it until the next run or connection. Screen (`ScreenPanel.tsx`): the
  chosen image lives in `App` so it survives a section switch; file card, preview, what is sent and the estimate, and
  a progress group (`<progress>`, elapsed time and seconds since the keyboard last asked, `uploadTiming` in `format.ts`)
  that leads the panel while uploading and stays under the image with how the upload ended. Both use `Unavailable`;
  the header line comes from `calibrationLine` / `screenLine` (`describe.ts`, tested), and the board's own screen says
  "Calibrating" or "Uploading N%" during a run. Tried by the user in the app on the keyboard;
  the "run was lost to an unplug" message has not been confirmed there.
  Pairing (`PairingPanel.tsx`) replaces the workspace under the header while `pairingView` (`status.ts`, tested) says
  the user is needed: an import waits, the app listens for any reason but a halt (the banners cover halts), or a first
  connection is settling. Three steps (keyboard, profile, confirmation; done / current / blocked), a plain board, the
  reason, the facts, the overwrite warning, Confirm and sync (enabled exactly where the old panel offered it, with the
  unverified-firmware tick), Import (the header's file input) and Discard. While it is up the header shows no
  sections: the workspace is not reachable until the user confirms or discards. Seen by the user in the app on the
  keyboard, first connection (no pairing record) and Confirm and sync included.
- `crates/hm80-core` — the protocol in Rust, no I/O (`PacketReader`, `Profile`, `Host`), tested against vectors
  from the reference Python implementation (`tests/fixtures.json`). It has no factory profile: the factory `.hmc`
  is a test fixture only.
- `crates/hm80-serial` — the serial transport. `listen` only reads (hardware-verified: DTR must be asserted,
  unplug ends the loop, a busy port is detected). `serve` also writes, through one private function that only
  takes packets the `Host` built.
- `src-tauri` — the desktop app. The monitor thread runs `serve` with a fresh `Host` per connection; `sync.rs`
  holds the profile store (`store.rs`, `%APPDATA%\<identifier>\profile.hmc` + backups), the pairing record
  and the pure `decide()` that alone activates; commands validate everything. Listening is hardware-verified;
  pairing and syncing are not yet. A panic in the monitor thread is caught per connection (`monitor.rs`): the port is
  dropped, the core is told it disconnected, the window gets an error and the loop reconnects in listen mode through
  the same `decide()`; `log.rs` appends connection events, update failures and panics (with location, from a panic
  hook) to `log.txt` in the data folder, rotated once to `log.old` at 256 KiB. Neither the recovery nor the log has
  been seen by the user on hardware or on screen. `tray.rs`: the app lives in the tray; the window is created on demand (always
  on a spawned thread) and destroyed on close, `ExitRequested` without a code is prevented; the tooltip, the
  tray icon (`Look`: syncing, listening, attention, stopped, offline; PNGs in `src-tauri/icons/tray`, embedded with
  `include_image!`), the menu's disabled status line (`status_line`, upload progress in 5% steps) and "open the window
  when a decision is needed" follow published snapshots, each changed on the main thread only when it differs. The
  app and tray icons are drawn as SVGs next to their PNGs (`src-tauri/icons`) after the mockup. The user has seen the tray
  icons and tooltips on screen; the status line is not confirmed yet. Single instance uses the official
  plugin; autostart (`--autostart` = no window) uses the `auto-launch` crate directly in `CurrentUser` mode (the
  Tauri plugin writes under HKLM when elevated), both driven from Rust only. Not yet verified on screen.
  Key remapping (`assign_action` / `restore_keys`, catalog in `hm80-core` `CATALOG`) goes through `Core::edit`, which
  refuses any edit that takes the last Fn key off a layer among 0-4 that had one; hardware-verified. Key modes
  (`set_key_mode` / `get_modes`, table in `hm80-core` `MODES`) go through the same path: keys bound to a layer or Fn
  function only take Press, and Press removes a mode without a trace; hardware-verified. The random 1-5 ms delay (jitter, bit 15 of `time`, `gui.py:1133-1135`) is
  a `set_key_mode` argument for the modes whose `ModeSpec::jitter` is set (Press/Release, N Rapid fire, Rapid fire) and
  dropped for the others; the Keys tab checkbox reads and sets it. Hardware-verified (the flag is kept and cleared). Global settings change one
  at a time (`GlobalEdit` in `hm80-core`, `Core::set_global`): each command queues an edit that the next turn applies
  to the block the keyboard reported last, so its own layer and screen page changes survive; refused until settings
  are live. SOCD pairs (`set_socd_pair` / `clear_socd_pair`, SOCD section) and switching the keyboard's layer from a
  layer tab (`set_active_layer`) use it; hardware-verified.
  The calibration table is shown on the Calibration section (`Host::calibration()`, `get_calibration` with a `calibrationRev`
  in the snapshot, empty after a disconnect). Hardware-verified: the keyboard sends the whole table on every
  connection without the hello flag. Running calibration (`start_calibration` / `stop_calibration`, refused unless
  settings are live) sends only `19 01` (start) and `19 00` (stop and save), built by `Host::calibration_packet` only
  while active; `19 02` (factory reset of calibration) cannot be built. The hello's calibration-page flag (byte 28) is
  deliberately left at 0. While calibrating, `Core::edit` refuses every other setting; closing the window and tray
  Quit send the stop first (Quit waits at most 1 s for it to be written); a disconnect or a halt ends the run (the
  keyboard discards an unsaved run when unplugged); updates are refused while calibrating. Keys reported in the
  single-key form (`0xFE`) during a run are marked `measured`. Hardware-verified: calibration runs without the hello flag.
  Screen images (Screen section, PNG/JPG/BMP stills and animated GIFs): the window decodes the file (GIF frames with
  WebCodecs `ImageDecoder`, which yields whole composited frames in Chromium) and scales it to fit 240×135 on a canvas,
  and sends the RGBA pixels of all frames as the raw IPC body of `start_screen_upload` (`tauri::ipc::Request`,
  `InvokeBody::Raw`; size, frames, delay, alpha and extension as headers), never as a JSON array; `hm80-core`
  `screen.rs` builds the file (`ScreenFile::still`: RGB565 LE, alpha byte for PNG only, `user.<ext>`;
  `ScreenFile::animated`: up to 120 frames of one size, one delay in ms, no alpha, `user.gif`; announced size as
  `gui.py:137-138`, which for a GIF counts 3 bytes a pixel and so exceeds the file; chunk requests are bounded by the
  real file length; a GIF over 120 frames is refused, like the reference) and runs
  the upload inside the active `Host` session (`Host::screen_packet`, `Host::screen_upload`), so deactivating or
  halting drops it. New host packets: `1D 02 <u32 announce>` start, `1D 03 <20-byte name> <u32 length>` file header
  (reply to `1D 01`/`1D 05`), `1D 04 <u32 offset> <u8 n> <n bytes>` chunk (reply to `1D 03 <offset> <n>`, n clamped
  to 24), `1D 07` end (reply to `1D 05` after the file), `1D 06` cancel (`cancel_screen_upload`, and the reply to a
  chunk request outside the file or before the header, which fails the upload instead of sending data). `0x1D` from the
  keyboard is ignored unless an upload runs. It shares no code with firmware handling: `0x14`/`0x15` still halt the
  host. While an upload runs, calibration and every settings edit are refused, and so are pairing and updates; closing
  the window and tray Quit send the cancel first, like the calibration stop; a disconnect or halt marks it interrupted.
  Progress in the snapshot (`screenUpload`) is throttled to about 10 updates a second and carries the seconds since the
  keyboard last asked for data; nothing times out by itself. Hardware-verified with BMP and PNG stills and a cancel
  midway, and with animated GIFs (3 frames and 52 frames, and a cancel midway); an unplug during an upload has not
  been tried.
- Updates (`src-tauri/src/update.rs`): one thread checks and installs; its state (`UpdateView`: status, `offer`) reaches the window as the `update` event and `get_update`, not the core snapshot, so a window opened later
  sees an offer found while it was closed. No native dialogs and nothing in Details: updates are started from the tray only ("Check for updates…" and the
  "Automatic updates" check item), and while `offer` is set a strip under the header (`UpdateOffer` in
  `Header.tsx`) is the one place that shows checking / up to date / failed / downloading with progress, and asks "Install and restart" or "Later" (`dismiss_update`; `should_prompt` keeps Later until a check by
  hand). Details hides its diagnostics (heartbeats, firmware requests, paired firmware, the profile note) until "Firmware" is clicked ten times. A background find never opens the window; the tray item reads "Update to X.Y.Z…" and opens it. Installing
  (`install_update`) checks again so `relaunch_args` follow the window, and is refused while an import waits, while
  calibrating or uploading (`updateBlock` in `status.ts` says it in the window). The automatic check setting is
  `settings.json` in the data folder (`store::load_auto_update`, missing or unreadable = on). The dialog plugin stays
  for the Export save dialog and the autostart error. The window is created hidden with the app's background colour
  and shown when its page has loaded (`tray.rs`), so it never flashes white. Seen by the user in the app: the check
  and the setting from the tray, the hidden diagnostics, the window opening without a flash, an offer, a download with progress and an install
  (the installer shows its own small progress window: `installMode` is `passive`).
- `.github/workflows/ci.yml` — fmt, clippy (pedantic, `-D warnings`), cargo test, frontend tests and build. It runs
  only on PRs that touch the paths listed under `on.pull_request.paths`. When a file or folder that the build or
  the tests read is added, renamed or moved (a new crate, a config file, a fixtures folder), update that list in
  the same PR, or CI will silently skip changes to it.
- `.github/workflows/commits.yml` — the commit prefix and PR title check; runs on every PR.

## Process

- `README.md` is the product page: what the app does, how to install it, three lines on safety. Keep it short.
  Feature details, verification status and internals go to `docs/` (`using.md`, `how-it-works.md`,
  `development.md`) and to "Repository state" above, not to the README.
- Check current Tauri 2 and plugin APIs against the documentation, not memory: they have changed.
- Hardware behaviour (e.g. whether the `serialport` crate needs DTR/RTS set on Windows for this keyboard) is
  verified on the device, not assumed.
- The keyboard is attached to the dev machine. Before any hardware run, ask the user to close HM Driver,
  tray icon included. Never claim something works on hardware until the user has confirmed it.
- Before every PR all of these must pass:

  ```powershell
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  npm test
  npm run build
  ```

## Commits and releases

- Every commit on a PR branch starts with a Conventional Commits prefix: `feat`, `fix`, `perf`, `docs`,
  `refactor`, `test`, `ci`, `chore`; `!` after the type or a `BREAKING CHANGE:` footer for breaking changes. PRs
  are merged with merge commits (squash is disabled), so every branch commit lands on `main`, and release-please
  reads them to pick the next version and write `CHANGELOG.md`. A PR title is a plain sentence without a
  prefix: GitHub copies it into the merge commit body, release-please reads that too, and a prefixed title would
  repeat the changelog entry. CI checks both.
- Releases happen only by merging the release-please PR (`.github/workflows/release.yml`), which also builds the
  NSIS installer and attaches it to the release. Never bump versions by hand: release-please updates
  `Cargo.toml`, `Cargo.lock`, `package.json` and `package-lock.json` (see `release-please-config.json`).
  `tauri.conf.json` has no version on purpose; Tauri takes the one from `Cargo.toml`.
- The release build signs the installer for the in-app updater with the repository secret
  `TAURI_SIGNING_PRIVATE_KEY` and uploads it with its `.sig` and `latest.json`. Never regenerate the updater key pair
  or change `plugins.updater.pubkey` casually: installed apps accept only updates signed with the current key.
