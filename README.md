<h1 align="center">open-hm80</h1>

<p align="center">
  An open-source driver for the SikaKeyb / HEMU Castle HM80 Hall-effect keyboard.<br>
  Tune actuation, remap keys, set the lighting. A small Windows tray app instead of HM Driver.
</p>

<p align="center">
  <a href="https://github.com/ololonly/open-hm80/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/ololonly/open-hm80?label=download&color=2f7cf6"></a>
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-1d9c8d">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/ololonly/open-hm80?color=8a909b"></a>
</p>

<p align="center">
  <a href="https://github.com/ololonly/open-hm80/releases/latest"><b>Download for Windows</b></a>
</p>

![The open-hm80 window: the keyboard, its layers and the actuation settings](docs/screenshot.png)

## Why not HM Driver

open-hm80 runs in the tray with no window open and, after you pair it once, syncs by itself every time the keyboard
connects. If your profile is missing or damaged, it stops and asks instead of sending factory defaults. It saves the
profile atomically, so a crash cannot leave half a file, and keeps the last five backups. It refuses every firmware
request. And it is open source, so you can check all of this.

## What it does

- **Actuation and rapid trigger** per key, from 0.1 mm, with a live view of how far each key travels.
- **Remap any key** on five layers and the Fn layer: another key, media, navigation, lighting, layer switching.
- **Key modes**: tap / hold, press / release, rapid fire, light / heavy press.
- **SOCD pairs** for games: while both keys are held, the last one pressed wins.
- **Lighting** per layer.
- **Calibration**: see every key's calibration and re-run it after swapping switches.
- **Screen**: put a picture or an animated GIF on the keyboard's display.
- **Lives in the tray**, starts with Windows if you want, and offers updates when a new version is out.
- **Your stock profile comes with you**: it imports and exports the `.hmc` files of HM Driver.

## Compatibility

Tested on **one keyboard**: an HM80 (model `m14a`, USB `c019:1234`) on firmware **2.5.9**, with Windows 11.

| Firmware | What the app does |
| --- | --- |
| 2.5.9 | Works; the only version this app was tested on. |
| 2.5.3 to 2.5.7 | Pairs normally. HM80Driver, the project the protocol comes from, verified these; this app was not tested on them. |
| 2.5.8 | Refused. HM80Driver's author found this build broken, so the app only listens. |
| Any other | Warns that the version is unverified and needs an extra confirmation before it syncs. |

**Other boards are not supported**, including other SikaKeyb boards that use HM Driver, such as the HM66 and CK75.
The app looks only for USB `c019:1234` and never opens another device's port. If a board has that USB ID but reports
a model other than `m14a`, the app listens and never answers it. The window does not explain this yet: it keeps
saying that it is waiting for a few consistent heartbeats.

### Help test it

Reports from other HM80s, other firmware versions and other boards are very welcome, also when everything just works.
Open a [compatibility report](https://github.com/ololonly/open-hm80/issues/new?template=compatibility_report.yml) with:

- the firmware version, from the first line of the tray menu (for example "Syncing · Layer 1 · fw 2.5.9");
- `log.txt` from `%APPDATA%\io.github.ololonly.open-hm80` (it holds no key presses and no profile);
- for another board, its USB ID from Device Manager.

Please do not change your keyboard's firmware just to test.

## Get started

1. **Quit HM Driver**, its tray icon included. Only one program can talk to the keyboard at a time.
2. **Install** `open-hm80_…_x64-setup.exe` from the [latest release](https://github.com/ololonly/open-hm80/releases/latest).
   No administrator rights needed. The installer is not code-signed, so Windows shows "Windows protected your PC":
   choose **More info**, then **Run anyway**.
3. **Import your profile.** The app asks for the profile HM Driver keeps in `Documents\config.m14.hmc`.
4. **Confirm.** The app shows the keyboard's firmware version and asks once. From then on it syncs by itself every
   time the keyboard connects.

Closing the window keeps the app in the tray. Quit from the tray menu ends it; the keyboard keeps working on the
settings it stores.

### Why the installer isn't signed

The project has no code-signing certificate, so Windows cannot name a publisher. What you can check instead:

- Every release is built on GitHub by the public [release workflow](.github/workflows/release.yml) from the tagged
  commit, not on someone's computer.
- Updates are signed with a separate key (minisign). The app installs an update only if the signature matches the
  public key built into it. This does not cover the first installer you download by hand.
- Each new release is uploaded to VirusTotal; its release notes link to the scan and give the installer's SHA-256.

## Careful by design

The HM80 trusts whatever the host tells it, which is how a driver can leave it unusable or wipe its settings.
open-hm80 is built around not doing that:

- It only **listens** until you have confirmed a profile for this keyboard and this firmware.
- It **never sends firmware** and never answers a firmware request.
- It **never replaces your profile** with factory defaults. If the profile file is missing or damaged, it stops and
  asks.

More in [How it works](docs/how-it-works.md).

## Privacy

- **What it reads.** The keyboard reports its model, firmware, settings and calibration. About 33 times a second it
  also reports which key moved last and how deep it is. The app needs that for the live view. A recording of it could
  reveal what you type, so the app makes none: it keeps only the latest report, in memory.
- **What it stores.** Your profile and its backups, the pairing, the app's settings and a short log, all in
  `%APPDATA%\io.github.ololonly.open-hm80`. The log has connection events and errors, not key presses or your profile.
- **What it sends.** Nothing about you or the keyboard. It contacts only GitHub, to check this repository's releases
  for an update and to download one if you choose to install it. The check can be turned off in the tray menu.
- **No telemetry**, no accounts, no crash reports.

Details, with the exact fields: [What the app sees, keeps and sends](docs/how-it-works.md#what-the-app-sees-keeps-and-sends).

## Documentation

- [Using the app](docs/using.md): pairing, files and backups, the tray, updates, start with Windows.
- [How it works](docs/how-it-works.md): the safety model and the serial protocol.
- [Development](docs/development.md): building from source, tests, repository layout, releases.

## How this was built

The protocol comes from bvlthvzvr's HM80Driver. Development was AI-assisted (Claude Code), under the safety rules in
[CLAUDE.md](CLAUDE.md). Code changes go through CI, which runs `cargo fmt`, `clippy -D warnings` and the test suites,
including tests against reference vectors from HM80Driver.

## Credits

The protocol was reverse engineered by bvlthvzvr in [HM80Driver](https://github.com/bvlthvzvr/HM80Driver) (MIT).
open-hm80 ports that work and is tested against vectors produced by it.

Not affiliated with SikaKeyb, HEMU or the authors of HM Driver. [MIT license](LICENSE).
