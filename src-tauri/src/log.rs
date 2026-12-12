//! A small log file in the app's data folder, for bug reports: `log.txt`, and the previous one as `log.old`.
//! It holds connection events, update failures and panics; never the profile.

use std::any::Any;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "log.txt";
const OLD: &str = "log.old";
/// Past this size the file becomes `log.old`, replacing the previous one.
const MAX_BYTES: u64 = 256 * 1024;

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Log to `dir` from now on, and log every panic (message, thread and location) before the previous hook runs.
pub fn init(dir: PathBuf) {
    if DIR.set(dir).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
        let thread = std::thread::current();
        line(&format!("panic in thread {}{at}: {}", thread.name().unwrap_or("?"), panic_message(info.payload())));
        previous(info);
    }));
}

/// Append one timestamped line. Does nothing before [`init`].
pub fn line(text: &str) {
    if let Some(dir) = DIR.get() {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // Discarded on purpose: failing to write the log must never affect the app.
        let _ = append(dir, secs, text);
    }
}

/// What a panic said, if it said it in words.
pub fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

fn append(dir: &Path, secs: u64, text: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        fs::rename(&path, dir.join(OLD))?;
    }
    // One write per line, so lines from two threads do not mix.
    let entry = format!("{} {}\n", utc(secs), text.replace(['\r', '\n'], " "));
    OpenOptions::new().create(true).append(true).open(path)?.write_all(entry.as_bytes())
}

/// Seconds since the Unix epoch as `2026-12-12 08:30:05Z`.
fn utc(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days to a civil date (Howard Hinnant's `civil_from_days`), with years starting in March.
    let z = days + 719_468;
    let (era, day_of_era) = (z / 146_097, z % 146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let m = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * m + 2) / 5 + 1;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::temp_dir;

    #[test]
    fn timestamps_are_utc_dates() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(951_782_399), "2000-02-28 23:59:59Z");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00Z", "a leap day");
        assert_eq!(utc(951_868_800), "2000-03-01 00:00:00Z");
        assert_eq!(utc(1_797_064_205), "2026-12-12 08:30:05Z");
        assert_eq!(utc(4_107_542_399), "2100-02-28 23:59:59Z");
        assert_eq!(utc(4_107_542_400), "2100-03-01 00:00:00Z", "2100 is not a leap year");
    }

    #[test]
    fn panic_messages_are_read_from_both_string_kinds() {
        let caught = |f: fn()| std::panic::catch_unwind(f).expect_err("panics");
        assert_eq!(panic_message(&*caught(|| panic!("a real key"))), "a real key");
        assert_eq!(panic_message(&*caught(|| panic!("key {}", 7))), "key 7");
        assert_eq!(panic_message(&*caught(|| std::panic::panic_any(7))), "no message");
    }

    #[test]
    fn lines_are_appended_and_the_file_rotates_once() {
        let dir = temp_dir("log");
        append(&dir, 0, "first\nstill first").expect("writes");
        append(&dir, 60, "second").expect("writes");
        let text = fs::read_to_string(dir.join(FILE)).expect("exists");
        assert_eq!(text, "1970-01-01 00:00:00Z first still first\n1970-01-01 00:01:00Z second\n");
        assert!(!dir.join(OLD).exists());

        let big = "x".repeat(usize::try_from(MAX_BYTES).expect("fits"));
        append(&dir, 0, &big).expect("writes");
        append(&dir, 0, "after").expect("writes");
        assert!(fs::read_to_string(dir.join(OLD)).expect("rotated").starts_with("1970-01-01 00:00:00Z first"));
        assert_eq!(fs::read_to_string(dir.join(FILE)).expect("exists"), "1970-01-01 00:00:00Z after\n");

        fs::write(dir.join(FILE), &big).expect("writes");
        append(&dir, 0, &big).expect("writes");
        append(&dir, 0, "again").expect("writes");
        assert!(!fs::read_to_string(dir.join(OLD)).expect("exists").contains("first"), "the old one is replaced");
    }
}
