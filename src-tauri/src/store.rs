//! The profile file, the pairing record and the app's settings, all in the app's data directory.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use hm80_core::{FirmwareVersion, Profile, LAYERS};
use serde::{Deserialize, Serialize};

const PROFILE: &str = "profile.hmc";
const PAIRING: &str = "pairing.json";
const SETTINGS: &str = "settings.json";
/// Previous versions of the profile kept, as `profile.hmc.1` (newest) to `profile.hmc.5`.
const BACKUPS: usize = 5;
const PAIRING_FORMAT: u32 = 1;

/// The stored profile, as last read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    /// The file parsed as an HM80 profile.
    Ok(Profile),
    /// There is no profile file.
    Missing,
    /// The file could not be read or is not an HM80 profile; the reason, in words for the user.
    Corrupt(String),
}

/// What the user confirmed: this firmware, with a profile whose layers have these CRCs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    format: u32,
    /// The keyboard's firmware version at confirmation.
    pub firmware: [u8; 3],
    /// The master profile's layer CRCs, as the hello carries them.
    pub crcs: [u32; LAYERS],
}

impl Pairing {
    /// A pairing record in the current format.
    #[must_use]
    pub fn new(firmware: FirmwareVersion, crcs: [u32; LAYERS]) -> Self {
        Self { format: PAIRING_FORMAT, firmware: firmware.0, crcs }
    }
}

/// `profile.hmc` and `pairing.json` in one directory. Both are written atomically: a temporary file in the
/// same directory, flushed to disk, then renamed over the target.
///
/// Backups: before `profile.hmc` is overwritten it is copied to `profile.hmc.1`, the older copies moving up
/// to `profile.hmc.5` and the oldest dropped. That happens when the profile is replaced by an import, and
/// before the first write of each run; edits and lighting changes in between are not backed up one by one.
#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    backed_up: bool,
}

impl Store {
    /// The store in `dir`, which is created on the first write.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, backed_up: false }
    }

    /// The stored profile. Never substitutes anything for a missing or corrupt file.
    #[must_use]
    pub fn load_profile(&self) -> Loaded {
        match fs::read(self.dir.join(PROFILE)) {
            Ok(bytes) => Profile::from_hmc(&bytes).map_or_else(|e| Loaded::Corrupt(e.to_string()), Loaded::Ok),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Loaded::Missing,
            Err(e) => Loaded::Corrupt(e.to_string()),
        }
    }

    /// The pairing record. A missing, unreadable or unknown record counts as not paired, which asks the user again.
    #[must_use]
    pub fn load_pairing(&self) -> Option<Pairing> {
        let pairing: Pairing = serde_json::from_slice(&fs::read(self.dir.join(PAIRING)).ok()?).ok()?;
        (pairing.format == PAIRING_FORMAT).then_some(pairing)
    }

    /// Write the profile, after a backup if `replaced` by an import or if this is the run's first write.
    ///
    /// # Errors
    /// If the backup or the write fails. A failed write leaves the previous file in place.
    pub fn save_profile(&mut self, profile: &Profile, replaced: bool) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        if replaced || !self.backed_up {
            self.rotate()?;
            self.backed_up = true;
        }
        write_atomic(&self.dir.join(PROFILE), &profile.to_hmc())
    }

    /// Write the pairing record.
    ///
    /// # Errors
    /// If the write fails. A failed write leaves the previous record in place.
    pub fn save_pairing(&self, pairing: &Pairing) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_vec_pretty(pairing).map_err(io::Error::other)?;
        write_atomic(&self.dir.join(PAIRING), &json)
    }

    fn rotate(&self) -> io::Result<()> {
        let current = self.dir.join(PROFILE);
        if !current.exists() {
            return Ok(());
        }
        let backup = |n: usize| self.dir.join(format!("{PROFILE}.{n}"));
        for n in (1..BACKUPS).rev() {
            if backup(n).exists() {
                fs::rename(backup(n), backup(n + 1))?;
            }
        }
        fs::copy(current, backup(1)).map(drop)
    }
}

/// The app's own settings, `settings.json`. Nothing in it touches the profile or the pairing.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    check_for_updates: bool,
}

/// Whether to check for updates by itself. A missing or unreadable `settings.json` in `dir` means yes.
#[must_use]
pub fn load_auto_update(dir: &Path) -> bool {
    let settings = fs::read(dir.join(SETTINGS)).ok().and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok());
    settings.is_none_or(|s| s.check_for_updates)
}

/// Write whether to check for updates by itself, atomically like the profile.
///
/// # Errors
/// If the write fails. A failed write leaves the previous file in place.
pub fn save_auto_update(dir: &Path, on: bool) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(&Settings { check_for_updates: on }).map_err(io::Error::other)?;
    write_atomic(&dir.join(SETTINGS), &json)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    // Replaces the target in one step (MoveFileEx with MOVEFILE_REPLACE_EXISTING on Windows).
    fs::rename(tmp, path)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use hm80_core::Field;

    /// A valid profile for tests. The app itself has no factory profile.
    pub(crate) fn profile(press: u16) -> Profile {
        let mut p =
            Profile::from_hmc(include_bytes!("../../crates/hm80-core/assets/factory.m14.hmc")).expect("fixture");
        p.set(0, 0, Field::Press, press).expect("a real key");
        p
    }

    /// An empty directory of its own under the system temp dir.
    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hm80-app-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn loading_tells_missing_from_corrupt() {
        let dir = temp_dir("load");
        let mut store = Store::new(dir.clone());
        assert_eq!(store.load_profile(), Loaded::Missing);
        assert_eq!(store.load_pairing(), None);

        store.save_profile(&profile(100), false).expect("saves");
        assert_eq!(store.load_profile(), Loaded::Ok(profile(100)));

        fs::write(dir.join(PROFILE), b"not a profile").expect("writes");
        assert!(matches!(store.load_profile(), Loaded::Corrupt(_)));
        fs::write(dir.join(PAIRING), b"{").expect("writes");
        assert_eq!(store.load_pairing(), None, "an unreadable record is no pairing");
    }

    #[test]
    fn pairing_round_trips_and_rejects_other_formats() {
        let dir = temp_dir("pairing");
        let store = Store::new(dir.clone());
        let pairing = Pairing::new(FirmwareVersion([2, 5, 9]), [1, 2, 3, 4, 5, 6]);
        store.save_pairing(&pairing).expect("saves");
        assert_eq!(store.load_pairing(), Some(pairing));
        assert!(!dir.join("pairing.tmp").exists(), "the temporary file was renamed");

        let other = Pairing { format: 2, ..pairing };
        store.save_pairing(&other).expect("saves");
        assert_eq!(store.load_pairing(), None);
    }

    #[test]
    fn auto_update_is_on_unless_saved_off() {
        let dir = temp_dir("settings");
        assert!(load_auto_update(&dir), "no file");
        save_auto_update(&dir, false).expect("saves");
        assert!(!load_auto_update(&dir));
        assert!(!dir.join("settings.tmp").exists(), "the temporary file was renamed");
        fs::write(dir.join(SETTINGS), b"{").expect("writes");
        assert!(load_auto_update(&dir), "an unreadable file is the default");
        assert_eq!(Store::new(dir).load_profile(), Loaded::Missing, "no profile appeared");
    }

    #[test]
    fn backups_on_first_write_and_imports_only_and_at_most_five() {
        let dir = temp_dir("backups");
        let backups = || (1..=BACKUPS + 1).filter(|n| dir.join(format!("{PROFILE}.{n}")).exists()).count();
        let backup = |n: usize| Store::new(dir.clone()).load_profile_at(&format!("{PROFILE}.{n}"));

        let mut first_run = Store::new(dir.clone());
        first_run.save_profile(&profile(1), false).expect("saves");
        assert_eq!(backups(), 0, "nothing to back up yet");
        first_run.save_profile(&profile(2), false).expect("saves");
        assert_eq!(backups(), 0, "the first write of the run found no file");

        let mut next_run = Store::new(dir.clone());
        next_run.save_profile(&profile(3), false).expect("saves");
        assert_eq!((backups(), backup(1)), (1, Loaded::Ok(profile(2))), "first write of a run");
        next_run.save_profile(&profile(4), false).expect("saves");
        assert_eq!(backups(), 1, "edits are not backed up one by one");

        for press in 5..12 {
            next_run.save_profile(&profile(press), true).expect("saves");
        }
        assert_eq!(backups(), BACKUPS);
        assert_eq!((backup(1), backup(5)), (Loaded::Ok(profile(10)), Loaded::Ok(profile(6))));
        assert_eq!(next_run.load_profile(), Loaded::Ok(profile(11)));
    }

    impl Store {
        fn load_profile_at(&self, name: &str) -> Loaded {
            Profile::from_hmc(&fs::read(self.dir.join(name)).expect("exists")).map_or(Loaded::Missing, Loaded::Ok)
        }
    }
}
