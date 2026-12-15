# Using open-hm80: the details

What the app does on first connection, where it keeps its files, and how the tray, updates and autostart behave.
For a quick start see the [README](../README.md).

## Pairing

The first time, the app only listens and the window shows the setup screen in three steps: the keyboard found, a
profile, and the confirmation. Import the `.hmc` file of the official driver (`Documents\config.m14.hmc`) or a
backup with Import .hmc… there or in the header. The import waits until you confirm the pairing, which shows the
keyboard's firmware version and warns that this profile overwrites the keyboard's per-key settings (an unverified
firmware needs an extra tick). After that the app syncs by itself on every connection, as long as:

- the profile file loads,
- its layers are the ones confirmed (the app's own edits keep the pairing up to date),
- the keyboard reports the firmware version the pairing was confirmed for,
- and that firmware is not 2.5.8, which is reported broken and never paired.

Otherwise it keeps listening and says why: not paired yet, firmware changed, profile missing or unreadable,
profile changed outside the app, broken firmware, or the connection halted after a firmware request or an
identity change. A missing or unreadable profile is never replaced by factory defaults or a backup: import one.
Whenever a confirmation is needed (and while an imported profile waits), the same screen comes back with the reason;
the sections and the settings are hidden until you confirm or discard.

## Files

`%APPDATA%\io.github.ololonly.open-hm80\` (Tauri's app data directory):

- `profile.hmc`: the master copy, in the same format the official driver uses.
- `profile.hmc.1` … `profile.hmc.5`: backups, newest first. One is taken when an import replaces the profile and
  before the first write of each run, not on every edit.
- `pairing.json`: the confirmed firmware version and the profile's six layer CRCs.
- `settings.json`: the app's own settings (now only "Automatic updates"). Missing or unreadable means
  the defaults; it has nothing to do with the profile or the pairing.
- `log.txt`: a short log to attach to a bug report: the app's version at start, the keyboard connecting
  (port, firmware), syncing starting, halts, disconnects, a busy port, update failures and internal errors. It never
  holds the profile. Past 256 KiB it becomes `log.old`, replacing the previous one.

All but the log are written to a temporary file first and then renamed over the old one. If the app stops between
writing the profile and the pairing, the two no longer match and the app asks again.

## Tray

The app lives in the system tray and keeps syncing with no window open. Closing the window destroys it
(its WebView2 processes exit) but not the app. Left-click the tray icon to open the window; the menu starts with a greyed-out line
that says what the app does (for example "Syncing · Layer 1 · fw 2.5.9", "Needs attention · firmware changed",
"Calibrating", "Uploading 45%" in steps of 5%), then has Open window, Start with Windows, Check for updates…, Automatic
updates and Quit. Quit ends the app; the keyboard keeps working on the settings it stores. The tooltip says the same
in short: syncing, listening, needs attention, broken firmware or halted (listening only), port busy (close HM
Driver), or keyboard not connected. The icon carries a badge: teal while syncing, an amber ring while only listening,
amber "!" when a decision is needed, red "×" when the port is busy, the host halted or the firmware is the broken
build, and the icon is greyed out with no keyboard. Not yet seen on screen. When a decision is needed (not paired, firmware changed, profile
missing, unreadable or changed outside the app) and no window is open, the app opens it once; it does not reopen
it for the same reason after you close it.

## One instance

Starting the app again only brings the running instance's window forward; the second process
exits before it touches the port or the files.

## Updates

About 30 seconds after it starts and then every 6 hours, the installed app fetches
`https://github.com/ololonly/open-hm80/releases/latest/download/latest.json`, unless "Automatic updates"
in the tray menu is off (it is on by default). "Check for updates…" in the
tray menu opens the window and checks at once, whatever that setting says. GitHub is the only server the app contacts (that file, and the installer when you choose Install),
with a plain request that carries no data about you or the keyboard. When a newer
version is out, the app asks first, in the window, never in a separate dialog: a strip under the header names the
version and has "Install and restart" and "Later". The answer to a check from the tray is shown in the same strip. A background check never opens the
window by itself: the offer waits until you open it, and the tray item then reads "Update to X.Y.Z…". Install downloads the installer from the GitHub release, checks
its signature against the public key built into the app, and runs it without questions (a progress bar, no
administrator rights); the app exits, which closes the keyboard's port, and the installer starts the new version.
Syncing pauses for those seconds; the keyboard keeps working on the settings it stores. The window shows the download's
progress and reopens after the update if it was open when you pressed Install. Later is not asked again for the same
version until the app restarts or you check by hand; the tray item still leads to it. A failed background check (offline, no
release file yet, a bad signature) changes nothing and says nothing; a check you started shows the error in the strip.
Installing is refused while an imported profile waits for confirmation, while calibrating and during a screen upload;
the window says why. Development builds never update. Not yet seen in the installed app.

## Start with Windows

Off by default; toggle it in the tray menu. It adds the value `open-hm80` under
`HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` (always the current user's hive, even if the
app runs as administrator), the command line being the app's path with `--autostart`, and marks it enabled under
`...\CurrentVersion\Explorer\StartupApproved\Run`. It is listed in Task Manager → Startup apps; disabling it there
also unticks the menu item. With `--autostart` the app starts in the tray without a window.
