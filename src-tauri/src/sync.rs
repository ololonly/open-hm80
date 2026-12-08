//! When the app syncs with the keyboard, and the state shared by the connection loop and the commands.
//!
//! Everything that changes the profile, the pairing record or the host goes through [`Core`], behind one
//! mutex. The connection loop calls [`Core::turn`] after every read; commands only change `Core`, and the next
//! turn (at most 200 ms later, the port's read timeout) hands the result to the host.

use hm80_core::{
    Action, ActivationBlocker, Actuation, ActuationProblem, BindingProblem, CalibrationCommand, CalibrationEntry,
    Field, FirmwareVersion, GlobalEdit, GlobalsProblem, Host, Identity, KeyBinding, KeyMode, Mode, Profile,
    ProfileError, ScreenCommand, ScreenFile, ScreenUploadState, AUTO_OFF_MAX, COUNT_RANGE, LAYERS, LIGHTING_SIZE,
    NKEYS, TIME_RANGE,
};
use hm80_serial::Outgoing;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crate::snapshot::{CalibrationView, ProfileStatus, ScreenState, ScreenUploadView, Snapshot};

/// The keyboard may ask for hundreds of chunks a second; the window hears about progress at most this often.
const SCREEN_PROGRESS_PERIOD: Duration = Duration::from_millis(100);

/// The file for an image from the window: `rgba` holds `frames` frames of `width × height` pixels back to back,
/// already scaled to fit the screen; `ext` is the file's extension. A GIF becomes an animation with one `delay_ms`
/// for all frames; anything else is a still image (one frame, no delay), with `alpha` for PNG only.
///
/// # Errors
/// If the image is refused, as a sentence for the window.
pub fn screen_upload_file(
    ext: &str,
    width: u16,
    height: u16,
    frames: u16,
    delay_ms: u16,
    alpha: bool,
    rgba: &[u8],
) -> Result<ScreenFile, String> {
    let file = if ext.eq_ignore_ascii_case("gif") {
        if alpha {
            return Err("GIFs are sent without transparency.".into());
        }
        ScreenFile::animated(width, height, frames, delay_ms, rgba)
    } else if frames != 1 || delay_ms != 0 {
        return Err("Only GIFs can have several frames or a delay.".into());
    } else {
        ScreenFile::still(ext, width, height, alpha, rgba)
    };
    file.map_err(|e| {
        let mut text = e.to_string();
        text[..1].make_ascii_uppercase();
        format!("{text}.")
    })
}

/// The app's view of the latest screen upload.
#[derive(Debug)]
struct ScreenJob {
    state: ScreenState,
    sent: usize,
    total: usize,
    requests: u64,
    /// When the keyboard last asked for a chunk, or when the upload was queued.
    last_request: Instant,
    error: Option<String>,
}
use crate::store::{Loaded, Pairing, Store};

/// Why the app keeps listening and needs the user. Serialized as `{ "kind": "not-paired", ... }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Attention {
    /// No pairing was confirmed yet.
    NotPaired,
    /// The keyboard runs another firmware than the one the pairing was confirmed for.
    FirmwareChanged {
        /// The firmware at confirmation.
        paired: [u8; 3],
        /// The firmware the keyboard reports now.
        current: [u8; 3],
    },
    /// There is no profile file.
    ProfileMissing,
    /// The profile file cannot be read or is not an HM80 profile.
    ProfileCorrupt,
    /// The profile file's layers differ from the confirmed ones: it was changed outside the app.
    ProfileChanged,
    /// The firmware is the build reported as broken; pairing is refused.
    BrokenFirmware,
    /// The host stopped for this connection (firmware request or identity change; see `halt`).
    Halted,
}

/// What to do with a connection whose host is listening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision<'a> {
    /// Start answering with this profile.
    Activate(&'a Profile),
    /// Not enough heartbeats yet; nothing to tell the user.
    Wait,
    /// Keep listening and tell the user why.
    Listen(Attention),
}

/// Whether to activate: only for a profile file that loaded, whose layers and the keyboard's firmware are the ones
/// the user confirmed, and never for the broken firmware or a halted host.
#[must_use]
pub fn decide<'a>(
    profile: &'a Loaded,
    pairing: Option<&Pairing>,
    identity: Option<Identity>,
    blocker: Option<ActivationBlocker>,
) -> Decision<'a> {
    let firmware = match (blocker, identity) {
        (Some(ActivationBlocker::Halted(_)), _) => return Decision::Listen(Attention::Halted),
        (None, Some(identity)) => identity.firmware,
        _ => return Decision::Wait,
    };
    if firmware.is_broken() {
        return Decision::Listen(Attention::BrokenFirmware);
    }
    let profile = match profile {
        Loaded::Ok(profile) => profile,
        Loaded::Missing => return Decision::Listen(Attention::ProfileMissing),
        Loaded::Corrupt(_) => return Decision::Listen(Attention::ProfileCorrupt),
    };
    let Some(pairing) = pairing else { return Decision::Listen(Attention::NotPaired) };
    if pairing.firmware != firmware.0 {
        return Decision::Listen(Attention::FirmwareChanged { paired: pairing.firmware, current: firmware.0 });
    }
    if pairing.crcs != profile.crcs() {
        return Decision::Listen(Attention::ProfileChanged);
    }
    Decision::Activate(profile)
}

/// What the last turn saw of the connection, for commands that depend on it.
#[derive(Debug, Clone, Copy)]
struct Link {
    firmware: Option<FirmwareVersion>,
    blocker: Option<ActivationBlocker>,
    active: bool,
    ready: bool,
}

/// An imported profile waiting for confirmation.
#[derive(Debug)]
struct Pending {
    profile: Profile,
    name: String,
}

/// The profile, the pairing and what is queued for the keyboard.
#[derive(Debug)]
pub struct Core {
    store: Store,
    profile: Loaded,
    pairing: Option<Pairing>,
    pending: Option<Pending>,
    profile_rev: u64,
    /// What the keyboard reported of its calibration in this connection (read only), and its revision.
    calibration: BTreeMap<u8, CalibrationEntry>,
    calibration_rev: u64,
    /// Whether the keyboard was told to calibrate in this connection and not yet to stop.
    calibrating: bool,
    /// Keys the keyboard measured in the latest run of this connection; kept after Stop to show what was saved.
    measured: BTreeSet<u8>,
    /// A calibration command for the next turn, and whether the last turn handed one to the port.
    calibration_command: Option<CalibrationCommand>,
    calibration_in_flight: bool,
    /// The latest screen upload of this app run, a start or cancel for the next turn, whether the last turn handed
    /// one to the port, and the progress last published with when it was published.
    screen: Option<ScreenJob>,
    screen_command: Option<ScreenCommand>,
    screen_in_flight: bool,
    screen_shown: Option<(Instant, ScreenUploadView)>,
    link: Option<Link>,
    attention: Option<Attention>,
    /// The last failure to save what the keyboard reported.
    problem: Option<String>,
    lighting: [Option<[u8; LIGHTING_SIZE]>; LAYERS],
    /// Global settings to change, applied in order to the block the keyboard last reported.
    globals: Vec<GlobalEdit>,
    snapshot: Snapshot,
    sent: Option<Snapshot>,
}

const SCREEN_BUSY: &str = "Wait for the screen upload to finish, or cancel it, first.";

fn save_failed(e: &std::io::Error) -> String {
    format!("Could not save to the app's data folder: {e}.")
}

fn describe(problem: ActuationProblem) -> String {
    let mm = |v: u16| format!("{:.2}", f64::from(v) / 100.0);
    match problem {
        ActuationProblem::TooShallow => {
            "Actuation and reset must be at least 0.01 mm, and initial + actuation at least 0.10 mm.".into()
        }
        ActuationProblem::TriggerBeyondTravel { depth, travel } => {
            format!("Initial + actuation is {} mm, deeper than the key travel ({} mm).", mm(depth), mm(travel))
        }
        ActuationProblem::ResetBeyondTravel { release, travel } => {
            format!("Reset is {} mm, deeper than the key travel ({} mm).", mm(release), mm(travel))
        }
    }
}

/// A refused binding in words for the user.
fn binding_failed(e: &ProfileError) -> String {
    match e {
        ProfileError::Binding(problem) => match problem {
            BindingProblem::UnknownAction(action) => {
                format!("{} is not an action this app can assign.", action.label())
            }
            BindingProblem::ModeNotSettable(mode) => {
                format!("{} can only be shown or removed (Restore default), not set.", mode.name())
            }
            BindingProblem::MissingAction => "Pick every key this mode sends first.".into(),
            BindingProblem::UnusedSecondAction(_) => "This mode sends only one key.".into(),
            BindingProblem::CountOutOfRange(count) => format!(
                "{count} is outside {}-{}.",
                COUNT_RANGE.start(),
                COUNT_RANGE.end()
            ),
            BindingProblem::TimeOutOfRange(time) => {
                format!("{time} ms is outside {}-{} ms.", TIME_RANGE.start(), TIME_RANGE.end())
            }
            BindingProblem::JitterUnsupported => "This mode has no timing to vary.".into(),
            BindingProblem::LayerFunctionWithMode => "Refused: layer and Fn keys can only be plain Press keys, and                  a mode cannot send a layer function. What the keyboard would do is unknown."
                .into(),
        },
        other => other.to_string(),
    }
}

/// A refused global setting in words for the user.
fn globals_failed(e: &ProfileError) -> String {
    let ProfileError::Globals(problem) = e else { return e.to_string() };
    match problem {
        GlobalsProblem::NoSuchLayer(layer) => format!("Layer {} has no such setting.", layer + 1),
        GlobalsProblem::NoSuchPair(pair) => format!("There is no SOCD pair {}.", pair + 1),
        GlobalsProblem::AutoOffTooLong(minutes) => format!("{minutes} min is longer than {AUTO_OFF_MAX} min."),
        GlobalsProblem::NoSuchKey(key) => format!("There is no key {key}."),
        GlobalsProblem::SameKey => "Select two different keys.".into(),
        GlobalsProblem::TravelDiffers => "Both keys of a pair must have the same switch travel.".into(),
        GlobalsProblem::InOtherPair(_) => "One of these keys is already in the other pair of this layer.".into(),
    }
}

/// The project's Fn guard: an edit may not take the last Fn key off a layer among 0-4 that had one, or the Fn layer
/// (with its layer and lighting keys) could no longer be reached from it. Layers already without Fn are not checked.
fn keeps_fn(before: &Profile, after: &Profile) -> Result<(), String> {
    let (had, has) = (before.fn_reachable(), after.fn_reachable());
    match (0..had.len()).find(|&layer| had[layer] && !has[layer]) {
        Some(layer) => Err(format!(
            "Refused: {} would be left without an Fn key, so the Fn layer could not be reached from it. Put Fn on              another key of this layer first.",
            after.name(layer).map_err(|e| e.to_string())?
        )),
        None => Ok(()),
    }
}

impl Core {
    /// Load the profile and the pairing record from `store`.
    #[must_use]
    pub fn new(store: Store) -> Self {
        Self {
            profile: store.load_profile(),
            pairing: store.load_pairing(),
            store,
            pending: None,
            profile_rev: 0,
            calibration: BTreeMap::new(),
            calibration_rev: 0,
            calibrating: false,
            measured: BTreeSet::new(),
            calibration_command: None,
            calibration_in_flight: false,
            screen: None,
            screen_command: None,
            screen_in_flight: false,
            screen_shown: None,
            link: None,
            attention: None,
            problem: None,
            lighting: [None; LAYERS],
            globals: Vec::new(),
            snapshot: Snapshot::default(),
            sent: None,
        }
    }

    /// One turn of the connection loop: activate if [`decide`] allows it, hand the host the current profile and
    /// queued settings, and fold what the keyboard reported into the profile.
    pub fn turn(&mut self, host: &mut Host) -> Outgoing {
        let mut out = Outgoing::default();
        self.attention = None;
        // serve() writes a turn's packets before the next read, so what the last turn handed over is written now.
        self.calibration_in_flight = false;
        self.screen_in_flight = false;
        if host.calibration() != &self.calibration {
            self.calibration.clone_from(host.calibration());
            self.calibration_rev += 1;
        }
        let measured = host.take_just_calibrated();
        if self.calibrating && !measured.is_subset(&self.measured) {
            self.measured.extend(measured);
            self.calibration_rev += 1;
        }
        if host.mode() == Mode::Listen {
            match decide(&self.profile, self.pairing.as_ref(), host.identity(), host.activation_blocker()) {
                Decision::Activate(profile) => {
                    // decide() saw no blocker, so activation succeeds.
                    let _ = host.activate(profile.clone());
                }
                Decision::Wait => {}
                Decision::Listen(reason) => self.attention = Some(reason),
            }
        }
        if host.mode() == Mode::Active {
            if let Loaded::Ok(profile) = &self.profile {
                if host.profile() != Some(profile) {
                    host.set_profile(profile.clone());
                }
            }
            for (layer, lighting) in self.lighting.iter_mut().enumerate() {
                if let Some(lighting) = lighting.take() {
                    host.set_lighting(layer, lighting);
                    out.lighting = true;
                }
            }
            // On the keyboard's own latest block, so the layer and screen page it changed itself stay as they are.
            if let Some(mut globals) = host.globals().copied().filter(|_| !self.globals.is_empty()) {
                for edit in self.globals.drain(..) {
                    edit.apply(&mut globals);
                }
                host.set_globals(globals);
                out.globals = true;
            }
            self.globals.clear();
            out.calibration = self.calibration_command.take();
            self.calibration_in_flight = out.calibration.is_some();
            self.follow_screen(host);
            out.screen = self.screen_command.take();
            self.screen_in_flight = out.screen.is_some();
            // After the queue, so a change made here is not undone by the keyboard's older report.
            self.problem = self.adopt(host).err();
        } else {
            self.lighting = [None; LAYERS];
            self.globals.clear();
            // Halted: nothing can be sent any more, and the keyboard drops an unsaved run when it is unplugged.
            self.end_calibration();
            self.interrupt_screen();
        }
        self.link = Some(Link {
            firmware: host.identity().map(|id| id.firmware),
            blocker: host.activation_blocker(),
            active: host.mode() == Mode::Active,
            ready: host.ready(),
        });
        out
    }

    /// The connection ended: nothing is connected, nothing stays queued.
    pub fn disconnected(&mut self) {
        self.link = None;
        self.attention = None;
        if !self.calibration.is_empty() {
            self.calibration.clear();
            self.calibration_rev += 1;
        }
        // The keyboard discards a run that was not stopped before the connection ended.
        self.end_calibration();
        self.interrupt_screen();
        self.lighting = [None; LAYERS];
        self.globals.clear();
    }

    /// The connection stopped answering (unplugged or halted) while an upload ran: nothing more can be sent for it.
    fn interrupt_screen(&mut self) {
        if let Some(job) = self.screen.as_mut().filter(|job| job.state.running()) {
            job.state = ScreenState::Interrupted;
        }
        self.screen_command = None;
        self.screen_in_flight = false;
    }

    /// Fold the host's upload progress into the job, once the start was handed over.
    fn follow_screen(&mut self, host: &Host) {
        if matches!(self.screen_command, Some(ScreenCommand::Start(_))) {
            return;
        }
        let Some(job) = self.screen.as_mut().filter(|job| job.state.running()) else { return };
        let Some(progress) = host.screen_upload() else {
            // The host refused the start or ended the session: the upload is not going on.
            job.state = ScreenState::Interrupted;
            return;
        };
        if progress.requests != job.requests {
            job.requests = progress.requests;
            job.last_request = Instant::now();
        }
        (job.sent, job.total) = (progress.sent, progress.total);
        job.state = match progress.state {
            ScreenUploadState::Waiting => ScreenState::Waiting,
            ScreenUploadState::Sending => ScreenState::Sending,
            ScreenUploadState::Done => ScreenState::Done,
            ScreenUploadState::Cancelled => ScreenState::Cancelled,
            ScreenUploadState::Failed { offset, length } => {
                job.error = Some(format!(
                    "The keyboard asked for {length} byte(s) at offset {offset}, outside the image. The app cancelled \
                     the upload instead of sending them."
                ));
                ScreenState::Failed
            }
        };
    }

    /// Whether a screen upload runs (queued, announced or sending).
    #[must_use]
    pub fn screen_running(&self) -> bool {
        self.screen.as_ref().is_some_and(|job| job.state.running())
    }

    /// Upload a file built by [`screen_upload_file`] to the keyboard's screen.
    ///
    /// # Errors
    /// If not syncing, calibrating, or another upload runs or is still being cancelled.
    pub fn start_screen_upload(&mut self, file: ScreenFile) -> Result<(), String> {
        self.require_live()?;
        if self.calibrating {
            return Err("Stop calibration first.".into());
        }
        if self.screen_running() {
            return Err("An upload is already running.".into());
        }
        if self.screen_command.is_some() {
            return Err("The previous upload is still being cancelled. Try again in a moment.".into());
        }
        self.screen = Some(ScreenJob {
            state: ScreenState::Waiting,
            sent: 0,
            total: file.bytes().len(),
            requests: 0,
            last_request: Instant::now(),
            error: None,
        });
        self.screen_command = Some(ScreenCommand::Start(file));
        Ok(())
    }

    /// Cancel the running upload (`1D 06`). Does nothing unless one runs; a start that never reached the port is
    /// simply dropped.
    pub fn cancel_screen_upload(&mut self) {
        let Some(job) = self.screen.as_mut().filter(|job| job.state.running()) else { return };
        job.state = ScreenState::Cancelled;
        self.screen_command = match self.screen_command.take() {
            Some(ScreenCommand::Start(_)) => None,
            _ => Some(ScreenCommand::Cancel),
        };
    }

    /// Whether a screen command is queued or was handed to the port and may not be written yet.
    #[must_use]
    pub fn screen_unsent(&self) -> bool {
        self.screen_command.is_some() || self.screen_in_flight
    }

    /// The upload as the window sees it at `now`: changes of state at once, progress at most every
    /// [`SCREEN_PROGRESS_PERIOD`].
    fn screen_view(&mut self, now: Instant) -> Option<ScreenUploadView> {
        let job = self.screen.as_ref()?;
        let view = ScreenUploadView {
            state: job.state,
            sent: job.sent,
            total: job.total,
            idle_secs: job.state.running().then(|| now.saturating_duration_since(job.last_request).as_secs()),
            error: job.error.clone(),
        };
        match &self.screen_shown {
            Some((at, shown))
                if shown.state == view.state && now.saturating_duration_since(*at) < SCREEN_PROGRESS_PERIOD =>
            {
                Some(shown.clone())
            }
            _ => {
                self.screen_shown = Some((now, view.clone()));
                Some(view)
            }
        }
    }

    fn end_calibration(&mut self) {
        if self.calibrating || !self.measured.is_empty() {
            self.calibration_rev += 1;
        }
        self.calibrating = false;
        self.measured.clear();
        self.calibration_command = None;
        self.calibration_in_flight = false;
    }

    /// Tell the keyboard to start measuring keys (`19 01`). The keys measured from now on are marked fresh.
    ///
    /// # Errors
    /// If not syncing or the keyboard has not reported its settings yet.
    pub fn start_calibration(&mut self) -> Result<(), String> {
        self.require_live()?;
        if self.calibrating {
            return Ok(());
        }
        if self.screen_running() {
            return Err(SCREEN_BUSY.into());
        }
        self.calibrating = true;
        self.measured.clear();
        self.calibration_command = Some(CalibrationCommand::Start);
        self.calibration_rev += 1;
        Ok(())
    }

    /// Tell the keyboard to stop and save (`19 00`). Does nothing unless calibration was started.
    ///
    /// # Errors
    /// If not syncing or the keyboard has not reported its settings yet.
    pub fn stop_calibration(&mut self) -> Result<(), String> {
        if !self.calibrating {
            return Ok(());
        }
        self.require_live()?;
        self.calibrating = false;
        // A start that was never written needs no stop.
        self.calibration_command =
            (self.calibration_command != Some(CalibrationCommand::Start)).then_some(CalibrationCommand::Stop);
        self.calibration_rev += 1;
        Ok(())
    }

    /// Whether a calibration command is queued or was handed to the port and may not be written yet.
    #[must_use]
    pub fn calibration_unsent(&self) -> bool {
        self.calibration_command.is_some() || self.calibration_in_flight
    }

    /// The keyboard is the authority for lighting and global settings (it changes them with Fn shortcuts), so
    /// the profile follows what it reports.
    fn adopt(&mut self, host: &Host) -> Result<(), String> {
        let (Loaded::Ok(current), Some(globals), true) = (&self.profile, host.globals(), host.ready()) else {
            return Ok(());
        };
        let lighting = host.lighting();
        if *globals == current.globals() && (0..LAYERS).all(|layer| lighting[layer] == current.lighting(layer).ok()) {
            return Ok(());
        }
        let mut draft = current.clone();
        for (layer, struct_) in lighting.iter().enumerate() {
            if let Some(struct_) = struct_ {
                draft.set_lighting(layer, *struct_).map_err(|e| e.to_string())?;
            }
        }
        draft.set_globals(*globals);
        self.commit(draft)
    }

    /// Save an edited profile and keep the pairing in step, so the app's own edits stay paired.
    fn commit(&mut self, profile: Profile) -> Result<(), String> {
        self.store.save_profile(&profile, false).map_err(|e| save_failed(&e))?;
        let crcs = profile.crcs();
        self.profile = Loaded::Ok(profile);
        self.profile_rev += 1;
        if let Some(paired) = self.pairing.filter(|p| p.crcs != crcs) {
            let pairing = Pairing::new(FirmwareVersion(paired.firmware), crcs);
            self.store.save_pairing(&pairing).map_err(|e| save_failed(&e))?;
            self.pairing = Some(pairing);
        }
        Ok(())
    }

    /// Keep a parsed `.hmc` file as the pending profile. It replaces nothing until the pairing is confirmed.
    ///
    /// # Errors
    /// If the file is not an HM80 profile.
    pub fn import(&mut self, hmc: &[u8], name: &str) -> Result<(), String> {
        let profile = Profile::from_hmc(hmc).map_err(|e| format!("Could not import {name}: {e}."))?;
        self.pending = Some(Pending { profile, name: name.chars().take(120).collect() });
        self.profile_rev += 1;
        Ok(())
    }

    /// Drop the pending profile.
    pub fn discard_import(&mut self) {
        if self.pending.take().is_some() {
            self.profile_rev += 1;
        }
    }

    /// Make the pending profile (or else the stored one) the master copy for the keyboard's current firmware.
    /// Writes the profile (with a backup), then the pairing record; the next turn activates. If the app stops
    /// between the two writes, the record does not match and the user is asked again.
    ///
    /// # Errors
    /// If the keyboard is not connected and stable, its firmware is broken or differs from `firmware` (the
    /// version the user was shown), there is no profile, or a write fails.
    pub fn confirm_pairing(&mut self, firmware: [u8; 3]) -> Result<(), String> {
        let link = self.link.ok_or("The keyboard is not connected.")?;
        if let Some(blocker) = link.blocker {
            return Err(format!("Pairing is not possible right now: {blocker}."));
        }
        let current = link.firmware.ok_or("No heartbeat from the keyboard yet.")?;
        if current.is_broken() {
            return Err(format!("Firmware {current} is reported broken. Pairing is refused."));
        }
        if self.screen_running() {
            return Err(SCREEN_BUSY.into());
        }
        if current.0 != firmware {
            return Err(format!(
                "The keyboard now reports firmware {current}, not {}. Read the notice again and confirm.",
                FirmwareVersion(firmware)
            ));
        }
        let (profile, replaced) = match (&self.pending, &self.profile) {
            (Some(pending), _) => (pending.profile.clone(), true),
            (None, Loaded::Ok(stored)) => (stored.clone(), false),
            (None, _) => return Err("Import a profile first.".into()),
        };
        self.store.save_profile(&profile, replaced).map_err(|e| save_failed(&e))?;
        let pairing = Pairing::new(current, profile.crcs());
        self.profile = Loaded::Ok(profile);
        self.pending = None;
        self.profile_rev += 1;
        self.store.save_pairing(&pairing).map_err(|e| save_failed(&e))?;
        self.pairing = Some(pairing);
        Ok(())
    }

    /// The calibration table of this connection, one slot per key; `None` where no entry arrived.
    #[must_use]
    pub fn calibration_view(&self) -> Vec<Option<CalibrationView>> {
        (0..NKEYS)
            .map(|key| {
                let key = u8::try_from(key).ok()?;
                let e = self.calibration.get(&key)?;
                Some(CalibrationView {
                    status: e.status,
                    rest: e.rest,
                    bottom: e.bottom,
                    measured: self.measured.contains(&key),
                })
            })
            .collect()
    }

    /// The profile to show: the pending import if there is one, else the stored profile.
    #[must_use]
    pub fn shown_profile(&self) -> Option<&Profile> {
        match (&self.pending, &self.profile) {
            (Some(pending), _) => Some(&pending.profile),
            (None, Loaded::Ok(stored)) => Some(stored),
            (None, _) => None,
        }
    }

    /// The stored profile as a `.hmc` file.
    ///
    /// # Errors
    /// If there is no stored profile.
    pub fn export(&self) -> Result<Vec<u8>, String> {
        match &self.profile {
            Loaded::Ok(stored) => Ok(stored.to_hmc()),
            _ => Err("There is no stored profile to export.".into()),
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut Profile) -> Result<(), String>) -> Result<(), String> {
        if !self.link.is_some_and(|link| link.active) {
            return Err("Settings can only be changed while the keyboard syncs.".into());
        }
        if self.pending.is_some() {
            return Err("Confirm or discard the imported profile first.".into());
        }
        // What the keyboard does with other writes while it measures keys is unknown.
        if self.calibrating {
            return Err("Stop calibration first.".into());
        }
        // The same for a screen upload, which writes into the keyboard's storage.
        if self.screen_running() {
            return Err(SCREEN_BUSY.into());
        }
        let Loaded::Ok(current) = &self.profile else { return Err("There is no stored profile.".into()) };
        let mut draft = current.clone();
        change(&mut draft)?;
        if draft == *current {
            return Ok(());
        }
        keeps_fn(current, &draft)?;
        self.commit(draft)
    }

    /// Change what `keys` on `layer` do, one key at a time through [`Profile::set_binding`].
    fn bind(
        &mut self,
        layer: usize,
        keys: &[usize],
        binding: impl Fn(&Profile, usize) -> Result<KeyBinding, ProfileError>,
    ) -> Result<(), String> {
        if keys.is_empty() {
            return Err("Select at least one key.".into());
        }
        self.edit(|draft| {
            for &key in keys {
                if key >= NKEYS {
                    return Err(format!("There is no key {key}."));
                }
                let binding = binding(draft, key).map_err(|e| binding_failed(&e))?;
                draft.set_binding(layer, key, binding).map_err(|e| binding_failed(&e))?;
            }
            Ok(())
        })
    }

    /// Make `keys` on `layer` plain keys sending `action`: [`Core::set_mode`] with Press.
    ///
    /// # Errors
    /// If not syncing, a key or the layer does not exist, the action is not known, or Fn would be lost.
    pub fn assign(&mut self, layer: usize, keys: &[usize], action: [u8; 3]) -> Result<(), String> {
        self.set_mode(layer, keys, KeyMode::Press, action, None, 0, 0, false)
    }

    /// Give `keys` on `layer` a key mode, like the reference's `apply_mode` (`gui.py:1118-1138`): the mode, its
    /// action, its second action or none, and its count and time. Count and time a mode does not use go back to
    /// the key's factory values, and `jitter` is kept only for the modes that offer it. So Press is also
    /// how a mode is removed, and a mode applied and then removed leaves no trace (`gui.py:1165-1168`).
    ///
    /// Beyond [`KeyBinding::check`], a key whose current action is a layer or Fn function only takes Press:
    /// what the firmware does with a mode on it is unknown.
    ///
    /// # Errors
    /// If not syncing, a key or the layer does not exist, the binding breaks a rule, or Fn would be lost.
    #[allow(clippy::too_many_arguments)]
    pub fn set_mode(
        &mut self,
        layer: usize,
        keys: &[usize],
        mode: KeyMode,
        action: [u8; 3],
        action2: Option<[u8; 3]>,
        count: u16,
        time: u16,
        jitter: bool,
    ) -> Result<(), String> {
        let spec =
            mode.spec().ok_or_else(|| binding_failed(&ProfileError::Binding(BindingProblem::ModeNotSettable(mode))))?;
        self.bind(layer, keys, |draft, key| {
            let (stored, factory) = (draft.binding(layer, key)?, KeyBinding::factory(layer, key)?);
            if mode != KeyMode::Press && stored.action.0[0] == 4 {
                return Err(ProfileError::Binding(BindingProblem::LayerFunctionWithMode));
            }
            Ok(KeyBinding {
                mode,
                action: Action(action),
                action2: action2.map_or(Action::NONE, Action),
                count: if spec.count.is_some() { count } else { factory.count },
                time: if spec.time.is_some() { time } else { factory.time },
                jitter: spec.jitter && jitter,
            })
        })
    }

    /// Put `keys` on `layer` back to what they do out of the box ([`KeyBinding::factory`]: mode, actions, count,
    /// time). Only the key assignment changes; actuation and everything else stay.
    ///
    /// # Errors
    /// If not syncing, a key or the layer does not exist, or Fn would be lost.
    pub fn restore(&mut self, layer: usize, keys: &[usize]) -> Result<(), String> {
        self.bind(layer, keys, |_, key| KeyBinding::factory(layer, key))
    }

    /// Set actuation and rapid trigger distances of `keys` on `layer`, checked against each key's travel.
    ///
    /// # Errors
    /// If not syncing, a key or the layer does not exist, or the values do not fit a key.
    pub fn set_actuation(&mut self, layer: usize, keys: &[usize], values: Actuation) -> Result<(), String> {
        if keys.is_empty() {
            return Err("Select at least one key.".into());
        }
        self.edit(|draft| {
            for &key in keys {
                if key >= NKEYS {
                    return Err(format!("There is no key {key}."));
                }
                let travel = draft.get(0, key, Field::Travel).map_err(|e| e.to_string())?;
                values.check(travel).map_err(describe)?;
                draft.set_actuation(layer, key, values).map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }

    /// Write one layer's lighting struct to the keyboard and keep the profile in step.
    ///
    /// # Errors
    /// If not syncing, the keyboard has not reported its lighting yet, or the layer does not exist.
    pub fn set_lighting(&mut self, layer: usize, lighting: [u8; LIGHTING_SIZE]) -> Result<(), String> {
        self.require_live()?;
        self.edit(|draft| draft.set_lighting(layer, lighting).map_err(|e| e.to_string()))?;
        self.lighting[layer] = Some(lighting);
        Ok(())
    }

    /// Change one global setting on the keyboard and keep the profile in step. Only that setting's bits are
    /// written: the next turn applies the edit to the block the keyboard reported last, not to a copy kept here.
    ///
    /// # Errors
    /// If not syncing, the keyboard has not reported its settings yet, or the edit breaks a rule.
    pub fn set_global(&mut self, edit: GlobalEdit) -> Result<(), String> {
        self.require_live()?;
        self.edit(|draft| draft.edit_globals(edit).map_err(|e| globals_failed(&e)))?;
        // Queued even if the profile already had it: the keyboard's block is what counts.
        self.globals.push(edit);
        Ok(())
    }

    fn require_live(&self) -> Result<(), String> {
        match self.link {
            Some(Link { active: true, ready: true, .. }) => Ok(()),
            _ => Err("This setting can only be changed while the keyboard syncs and has reported its settings.".into()),
        }
    }

    /// Complete `snapshot` with the profile and pairing state and keep it as the latest. Returns it if it
    /// differs from the last one returned, to be emitted.
    pub fn publish(&mut self, mut snapshot: Snapshot) -> Option<Snapshot> {
        snapshot.attention = self.attention;
        (snapshot.profile_status, snapshot.profile_error) = match &self.profile {
            Loaded::Ok(_) => (ProfileStatus::Ok, None),
            Loaded::Missing => (ProfileStatus::Missing, None),
            Loaded::Corrupt(e) => (ProfileStatus::Corrupt, Some(e.clone())),
        };
        snapshot.profile_rev = self.profile_rev;
        snapshot.calibration_rev = self.calibration_rev;
        snapshot.calibration_keys = self.calibration.len();
        snapshot.calibrating = self.calibrating;
        snapshot.screen_upload = self.screen_view(Instant::now());
        snapshot.pending_import = self.pending.as_ref().map(|p| p.name.clone());
        snapshot.paired_firmware = self.pairing.map(|p| p.firmware);
        if let Some(problem) = &self.problem {
            snapshot.error = Some(problem.clone());
        }
        self.snapshot = snapshot.clone();
        changed(&mut self.sent, &snapshot).then_some(snapshot)
    }

    /// [`Core::publish`] the latest snapshot again, after a command changed the profile state.
    pub fn republish(&mut self) -> Option<Snapshot> {
        self.publish(self.snapshot.clone())
    }

    /// The latest snapshot, for a window that just opened.
    #[must_use]
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
}

/// True when `snapshot` differs from the last one sent, and then remembers it. A snapshot changes when a packet
/// arrives or a command runs, so the emit rate is bounded by the keyboard's heartbeat (about 33 Hz).
fn changed(sent: &mut Option<Snapshot>, snapshot: &Snapshot) -> bool {
    let due = sent.as_ref() != Some(snapshot);
    if due {
        *sent = Some(snapshot.clone());
    }
    due
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Phase;
    use crate::store::tests::{profile, temp_dir};
    use hm80_core::{cmd, pkt, HaltReason, Packet, BROKEN_FIRMWARE, GLOBALS_SIZE, MIN_STABLE_HEARTBEATS, MODEL};

    const FW: FirmwareVersion = FirmwareVersion([2, 5, 9]);

    #[allow(clippy::unnecessary_wraps)] // the shape decide() takes
    fn identity(firmware: FirmwareVersion) -> Option<Identity> {
        Some(Identity { model: MODEL, firmware })
    }

    fn paired(p: &Profile, firmware: FirmwareVersion) -> Pairing {
        Pairing::new(firmware, p.crcs())
    }

    #[test]
    fn decides_like_the_table() {
        let ok = Loaded::Ok(profile(100));
        let p = profile(100);
        let pairing = paired(&p, FW);
        let listen = |reason| Decision::Listen(reason);

        assert_eq!(decide(&ok, Some(&pairing), identity(FW), None), Decision::Activate(&p), "all good");
        assert_eq!(decide(&Loaded::Missing, Some(&pairing), identity(FW), None), listen(Attention::ProfileMissing));
        assert_eq!(
            decide(&Loaded::Corrupt("bad".into()), Some(&pairing), identity(FW), None),
            listen(Attention::ProfileCorrupt)
        );
        assert_eq!(decide(&ok, None, identity(FW), None), listen(Attention::NotPaired));
        assert_eq!(
            decide(&Loaded::Ok(profile(101)), Some(&pairing), identity(FW), None),
            listen(Attention::ProfileChanged),
            "CRC mismatch"
        );
        assert_eq!(
            decide(&ok, Some(&pairing), identity(FirmwareVersion([2, 5, 7])), None),
            listen(Attention::FirmwareChanged { paired: [2, 5, 9], current: [2, 5, 7] })
        );
        let broken = paired(&p, BROKEN_FIRMWARE);
        assert_eq!(
            decide(&ok, Some(&broken), identity(BROKEN_FIRMWARE), None),
            listen(Attention::BrokenFirmware),
            "even when paired with it"
        );
        for reason in [HaltReason::FirmwareRequest, HaltReason::IdentityChanged] {
            assert_eq!(
                decide(&ok, Some(&pairing), identity(FW), Some(ActivationBlocker::Halted(reason))),
                listen(Attention::Halted)
            );
        }
        for blocker in [ActivationBlocker::NoHeartbeat, ActivationBlocker::Unstable] {
            assert_eq!(decide(&ok, Some(&pairing), identity(FW), Some(blocker)), Decision::Wait);
        }
        assert_eq!(decide(&ok, Some(&pairing), None, None), Decision::Wait);
    }

    #[test]
    fn unknown_firmware_can_be_paired() {
        let p = profile(100);
        let unknown = FirmwareVersion([9, 9, 9]);
        assert!(!unknown.is_known());
        assert_eq!(
            decide(&Loaded::Ok(p.clone()), Some(&paired(&p, unknown)), identity(unknown), None),
            Decision::Activate(&p)
        );
    }

    fn heartbeat(firmware: FirmwareVersion) -> Packet {
        let mut body = [0; 31];
        body[0] = cmd::HEARTBEAT;
        body[1..5].copy_from_slice(&MODEL);
        body[6..9].copy_from_slice(&firmware.0);
        body[10] = 0xff;
        pkt(&body)
    }

    /// A host that has seen enough heartbeats, and the keyboard's lighting and globals push.
    fn stable_host(firmware: FirmwareVersion) -> Host {
        let mut host = Host::new();
        for _ in 0..MIN_STABLE_HEARTBEATS {
            host.handle(&heartbeat(firmware));
        }
        let p = profile(100);
        for layer in 0..LAYERS {
            let mut body = vec![cmd::LIGHTING, u8::try_from(layer).expect("small")];
            body.extend(p.lighting(layer).expect("a layer"));
            host.handle(&pkt(&body));
        }
        let mut body = vec![cmd::GLOBALS];
        body.extend(p.globals());
        host.handle(&pkt(&body));
        host
    }

    fn core(name: &str) -> (Core, std::path::PathBuf) {
        let dir = temp_dir(name);
        (Core::new(Store::new(dir.clone())), dir)
    }

    #[test]
    fn first_run_listens_until_an_import_is_confirmed() {
        let (mut core, dir) = core("first-run");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        assert_eq!((host.mode(), core.attention), (Mode::Listen, Some(Attention::ProfileMissing)));
        assert!(core.set_actuation(0, &[0], Actuation { init: 0, press: 50, release: 50 }).is_err(), "not active");

        assert!(core.import(b"junk", "junk.hmc").is_err());
        core.import(&profile(100).to_hmc(), "mine.hmc").expect("a valid profile");
        core.turn(&mut host);
        assert_eq!(host.mode(), Mode::Listen, "importing never activates");
        assert_eq!(core.shown_profile(), Some(&profile(100)), "the pending profile is shown");
        assert!(core.export().is_err(), "nothing is stored yet");

        core.confirm_pairing(FW.0).expect("connected and stable");
        assert_eq!(Store::new(dir.clone()).load_profile(), Loaded::Ok(profile(100)));
        assert_eq!(Store::new(dir).load_pairing(), Some(paired(&profile(100), FW)));
        core.turn(&mut host);
        assert_eq!((host.mode(), core.attention), (Mode::Active, None));
        assert_eq!(host.profile(), Some(&profile(100)));
    }

    #[test]
    fn a_paired_profile_syncs_by_itself_on_the_next_run() {
        let (mut core, dir) = core("next-run");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&profile(100).to_hmc(), "mine.hmc").expect("valid");
        core.confirm_pairing(FW.0).expect("confirmed");

        let mut next = Core::new(Store::new(dir));
        let mut host = stable_host(FW);
        next.turn(&mut host);
        assert_eq!(host.mode(), Mode::Active);
    }

    #[test]
    fn confirmation_is_refused_when_unsafe() {
        let (mut core, _) = core("refused");
        core.import(&profile(100).to_hmc(), "mine.hmc").expect("valid");
        assert!(core.confirm_pairing(FW.0).unwrap_err().contains("not connected"));

        let mut unstable = Host::new();
        unstable.handle(&heartbeat(FW));
        core.turn(&mut unstable);
        assert!(core.confirm_pairing(FW.0).unwrap_err().contains("consistent"));

        let mut host = stable_host(FW);
        core.turn(&mut host);
        assert!(core.confirm_pairing([2, 5, 7]).unwrap_err().contains("2.5.9"), "the dialog showed another version");

        let mut broken = stable_host(BROKEN_FIRMWARE);
        core.turn(&mut broken);
        assert!(core.confirm_pairing(BROKEN_FIRMWARE.0).unwrap_err().contains("broken"));
        assert_eq!(core.attention, Some(Attention::BrokenFirmware));

        let mut halted = stable_host(FW);
        halted.handle(&pkt(&[cmd::FIRMWARE_REQUEST]));
        core.turn(&mut halted);
        assert!(core.confirm_pairing(FW.0).is_err());
        assert_eq!(core.attention, Some(Attention::Halted));
        assert_eq!(core.shown_profile(), Some(&profile(100)), "the import is still pending");
    }

    #[test]
    fn a_crash_between_the_two_writes_asks_again() {
        let (mut core, dir) = core("crash");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        core.confirm_pairing(FW.0).expect("confirmed");
        // A second confirmation that got as far as the profile file.
        Store::new(dir.clone()).save_profile(&profile(200), true).expect("saves");

        let mut next = Core::new(Store::new(dir));
        let mut host = stable_host(FW);
        next.turn(&mut host);
        assert_eq!((host.mode(), next.attention), (Mode::Listen, Some(Attention::ProfileChanged)));
    }

    #[test]
    fn a_firmware_change_asks_again_and_reconfirms_the_stored_profile() {
        let (mut core, dir) = core("firmware-change");
        let mut host = stable_host(FirmwareVersion([2, 5, 7]));
        core.turn(&mut host);
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        core.confirm_pairing([2, 5, 7]).expect("confirmed");

        let mut core = Core::new(Store::new(dir.clone()));
        let mut host = stable_host(FW);
        core.turn(&mut host);
        assert_eq!(core.attention, Some(Attention::FirmwareChanged { paired: [2, 5, 7], current: FW.0 }));
        assert_eq!(host.mode(), Mode::Listen);
        core.confirm_pairing(FW.0).expect("the stored profile is confirmed again");
        core.turn(&mut host);
        assert_eq!(host.mode(), Mode::Active);
        assert_eq!(Store::new(dir).load_pairing().map(|p| p.firmware), Some(FW.0));
    }

    #[test]
    fn missing_or_corrupt_files_keep_listening() {
        let (mut core, dir) = core("corrupt");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        core.confirm_pairing(FW.0).expect("confirmed");

        std::fs::write(dir.join("profile.hmc"), b"garbage").expect("writes");
        let mut corrupt = Core::new(Store::new(dir.clone()));
        let mut host = stable_host(FW);
        corrupt.turn(&mut host);
        assert_eq!((host.mode(), corrupt.attention), (Mode::Listen, Some(Attention::ProfileCorrupt)));
        assert!(corrupt.confirm_pairing(FW.0).unwrap_err().contains("Import"), "only an import helps");
        let snapshot = corrupt.publish(Snapshot::default()).expect("first");
        assert_eq!(snapshot.profile_status, ProfileStatus::Corrupt);
        assert!(snapshot.profile_error.is_some());

        std::fs::remove_file(dir.join("profile.hmc")).expect("removes");
        let mut missing = Core::new(Store::new(dir));
        missing.turn(&mut host);
        assert_eq!((host.mode(), missing.attention), (Mode::Listen, Some(Attention::ProfileMissing)));
    }

    fn active_core(name: &str) -> (Core, Host, std::path::PathBuf) {
        let (mut core, dir) = core(name);
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        core.confirm_pairing(FW.0).expect("confirmed");
        core.turn(&mut host);
        assert_eq!(host.mode(), Mode::Active);
        (core, host, dir)
    }

    #[test]
    fn edits_are_saved_handed_to_the_host_and_stay_paired() {
        let (mut core, mut host, dir) = active_core("edits");
        let values = Actuation { init: 5, press: 15, release: 12 };
        assert!(core.set_actuation(0, &[3, 84], values).unwrap_err().contains("no key 84"));
        assert!(core.set_actuation(6, &[3], values).is_err(), "no layer 6");
        assert!(core.set_actuation(0, &[3], Actuation { init: 0, press: 5, release: 5 }).unwrap_err().contains("0.10"));
        assert_eq!(host.profile(), Some(&profile(100)), "refused edits change nothing");

        core.set_actuation(1, &[3, 4], values).expect("valid");
        core.turn(&mut host);
        let edited = host.profile().expect("active").clone();
        assert_eq!(edited.actuation(1, 4), Ok(values));
        assert_eq!(Store::new(dir.clone()).load_profile(), Loaded::Ok(edited.clone()));
        assert_eq!(Store::new(dir.clone()).load_pairing().map(|p| p.crcs), Some(edited.crcs()));

        let mut next = Core::new(Store::new(dir));
        let mut host = stable_host(FW);
        next.turn(&mut host);
        assert_eq!(host.mode(), Mode::Active, "the app's own edits stay paired");
    }

    #[test]
    fn edits_wait_for_a_pending_import() {
        let (mut core, _, _) = active_core("pending-edit");
        core.import(&profile(300).to_hmc(), "b.hmc").expect("valid");
        assert!(core.set_actuation(0, &[1], Actuation { init: 0, press: 50, release: 50 }).is_err());
        core.discard_import();
        core.set_actuation(0, &[1], Actuation { init: 0, press: 50, release: 50 }).expect("no import pending");
    }

    const F12: usize = 12;
    const FN_KEY: usize = 79;
    const VOL_UP: [u8; 3] = [2, 2, 0xff];
    const SPACE: [u8; 3] = [0, 0x2c, 0xff];

    #[test]
    fn assignments_are_saved_handed_to_the_host_and_stay_paired() {
        let (mut core, mut host, dir) = active_core("assign");
        assert!(core.assign(3, &[], VOL_UP).unwrap_err().contains("Select"));
        assert!(core.assign(3, &[F12, 84], VOL_UP).unwrap_err().contains("no key 84"));
        assert!(core.assign(6, &[F12], VOL_UP).is_err(), "no layer 6");
        assert!(core.assign(3, &[F12], [3, 13, 0xff]).unwrap_err().contains("not an action"), "Flash is not offered");
        assert!(core.assign(3, &[F12], [1, 1, 0xff]).unwrap_err().contains("not an action"), "mouse");
        assert_eq!(host.profile(), Some(&profile(100)), "refused edits change nothing");

        core.assign(3, &[F12, 0], VOL_UP).expect("valid");
        core.turn(&mut host);
        let edited = host.profile().expect("active").clone();
        let factory = KeyBinding::factory(3, F12).expect("a key");
        let assigned = KeyBinding { action: Action(VOL_UP), ..factory };
        assert_eq!(
            (edited.binding(3, F12), edited.binding(3, 0)),
            (Ok(assigned), Ok(KeyBinding { action: Action(VOL_UP), ..factory }))
        );
        assert_eq!(edited.binding(2, F12), Ok(factory), "other layers keep theirs");
        assert_eq!(edited.actuation(3, F12), profile(100).actuation(3, F12), "actuation is untouched");
        assert_eq!(Store::new(dir.clone()).load_profile(), Loaded::Ok(edited.clone()));
        assert_eq!(Store::new(dir).load_pairing().map(|p| p.crcs), Some(edited.crcs()));

        core.assign(5, &[0], Action::NONE.0).expect("nothing is assignable");
        core.turn(&mut host);
        assert_eq!(host.profile().and_then(|p| p.binding(5, 0).ok()).map(|b| b.action), Some(Action::NONE));
    }

    #[test]
    fn restore_puts_back_the_factory_assignment() {
        let (mut core, mut host, _) = active_core("restore");
        core.assign(3, &[F12, 13], VOL_UP).expect("valid");
        core.assign(5, &[60], SPACE).expect("valid");
        assert!(core.restore(3, &[]).is_err() && core.restore(3, &[84]).is_err() && core.restore(6, &[0]).is_err());
        core.restore(3, &[F12, 13]).expect("valid");
        core.restore(5, &[60]).expect("valid");
        core.turn(&mut host);
        assert_eq!(host.profile(), Some(&profile(100)), "back to what it was");
    }

    #[test]
    fn no_edit_takes_the_last_fn_key_off_a_layer() {
        let (mut core, mut host, _) = active_core("fn-guard");
        let refused = core.assign(1, &[FN_KEY], SPACE).unwrap_err();
        assert!(refused.contains("Layer2") && refused.contains("Fn"), "{refused}");
        core.assign(1, &[0], Action::FN.0).expect("a second Fn key");
        core.assign(1, &[FN_KEY], SPACE).expect("Fn is still on Esc");
        assert!(core.assign(1, &[0], SPACE).unwrap_err().contains("Layer2"));
        core.assign(5, &[FN_KEY], SPACE).expect("the Fn layer is not guarded");
        core.turn(&mut host);
        assert_eq!(host.profile().expect("active").fn_reachable(), [true; 5]);
    }

    #[test]
    fn a_layer_already_without_fn_does_not_block_other_edits() {
        let mut without = profile(100);
        let space = KeyBinding { action: Action(SPACE), ..KeyBinding::factory(2, FN_KEY).expect("a key") };
        without.set_binding(2, FN_KEY, space).expect("valid");
        let (mut core, dir) = core("fn-missing");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&without.to_hmc(), "a.hmc").expect("valid");
        core.confirm_pairing(FW.0).expect("confirmed");
        core.turn(&mut host);
        core.assign(2, &[F12], VOL_UP).expect("layer 2 had no Fn to lose");
        core.assign(0, &[F12], VOL_UP).expect("layer 0 keeps its Fn");
        assert!(core.assign(0, &[FN_KEY], SPACE).is_err());
        core.restore(2, &[FN_KEY]).expect("Fn comes back");
        let Loaded::Ok(stored) = Store::new(dir).load_profile() else { panic!("stored") };
        assert_eq!(stored.fn_reachable(), [true; 5]);
    }

    const A_KEY: usize = 47;
    const A: [u8; 3] = [0, 4, 0xff];
    const B: [u8; 3] = [0, 5, 0xff];
    const L1: [u8; 3] = [4, 2, 0xff];

    #[test]
    fn every_mode_is_applied_read_back_and_removed_without_a_trace() {
        let (mut core, mut host, dir) = active_core("modes");
        for spec in hm80_core::MODES.iter().filter(|spec| spec.mode != KeyMode::Press) {
            let second = spec.action2.map(|_| B);
            core.set_mode(3, &[A_KEY, F12], spec.mode, A, second, 7, 50, true).expect(spec.name);
            core.turn(&mut host);
            let edited = host.profile().expect("active").clone();
            let expected = KeyBinding {
                mode: spec.mode,
                action: Action(A),
                action2: second.map_or(Action::NONE, Action),
                count: if spec.count.is_some() { 7 } else { 10 },
                time: if spec.time.is_some() { 50 } else { 10 },
                jitter: spec.jitter,
            };
            assert_eq!(
                (edited.binding(3, A_KEY), edited.binding(3, F12)),
                (Ok(expected), Ok(expected)),
                "{}",
                spec.name
            );
            assert_eq!(edited.actuation(3, A_KEY), profile(100).actuation(3, A_KEY), "actuation is untouched");
            assert_eq!(Store::new(dir.clone()).load_profile(), Loaded::Ok(edited));

            core.set_mode(3, &[A_KEY], KeyMode::Press, A, None, 0, 0, false).expect("Press removes the mode");
            core.restore(3, &[F12]).expect("so does restoring");
            core.turn(&mut host);
            assert_eq!(host.profile(), Some(&profile(100)), "{} leaves no trace", spec.name);
        }
        core.set_mode(3, &[A_KEY], KeyMode::RapidFire, A, None, 7, 50, false).expect("valid");
        core.set_mode(3, &[F12], KeyMode::LightHeavy, A, Some(B), 7, 0, true).expect("jitter is ignored where unused");
        core.turn(&mut host);
        let edited = host.profile().expect("active");
        assert!(!edited.binding(3, A_KEY).unwrap().jitter, "off unless asked for");
        assert!(!edited.binding(3, F12).unwrap().jitter, "dropped for a mode without it");
        core.restore(3, &[F12]).expect("restored");
        core.assign(3, &[A_KEY], A).expect("assigning a plain key removes the mode too");
        core.turn(&mut host);
        assert_eq!(host.profile(), Some(&profile(100)));
        assert_eq!(Store::new(dir).load_pairing().map(|p| p.crcs), Some(profile(100).crcs()), "still paired");
    }

    #[test]
    fn modes_are_refused_when_they_break_a_rule() {
        let (mut core, mut host, _) = active_core("mode-refusals");
        let mut refused = |mode: KeyMode, keys: &[usize], action, action2, count, time, why: &str| {
            let e = core.set_mode(3, keys, mode, action, action2, count, time, false).unwrap_err();
            assert!(e.contains(why), "{mode:?}: {e}");
        };
        refused(KeyMode::Cover, &[A_KEY], A, Some(B), 10, 10, "can only be shown");
        refused(KeyMode::Unknown(7), &[A_KEY], A, None, 10, 10, "can only be shown");
        refused(KeyMode::RapidFire, &[A_KEY], [1, 1, 0xff], None, 10, 50, "not an action");
        refused(KeyMode::ShortLong, &[A_KEY], A, Some([1, 1, 0xff]), 10, 50, "not an action");
        refused(KeyMode::ShortLong, &[A_KEY], A, None, 10, 50, "Pick");
        refused(KeyMode::ShortLong, &[A_KEY], A, Some(Action::NONE.0), 10, 50, "Pick");
        refused(KeyMode::RapidFire, &[A_KEY], Action::NONE.0, None, 10, 50, "Pick");
        refused(KeyMode::RapidFire, &[A_KEY], A, Some(B), 10, 50, "only one key");
        refused(KeyMode::NRapidFire, &[A_KEY], A, None, 0, 50, "outside 1-1000");
        refused(KeyMode::LightHeavy, &[A_KEY], A, Some(B), 1001, 50, "outside 1-1000");
        refused(KeyMode::RapidFire, &[A_KEY], A, None, 10, 4, "outside 5-5000");
        refused(KeyMode::PressRelease, &[A_KEY], A, Some(B), 10, 5001, "outside 5-5000");
        refused(KeyMode::RapidFire, &[A_KEY], L1, None, 10, 50, "layer");
        refused(KeyMode::ShortLong, &[A_KEY], A, Some(Action::FN.0), 10, 50, "layer");
        refused(KeyMode::ShortLong, &[A_KEY, FN_KEY], A, Some(B), 10, 50, "layer");
        refused(KeyMode::RapidFire, &[FN_KEY], SPACE, None, 10, 50, "layer");
        refused(KeyMode::Press, &[FN_KEY], SPACE, None, 10, 50, "Layer4");
        refused(KeyMode::RapidFire, &[], A, None, 10, 50, "Select");
        assert!(
            core.set_mode(5, &[60], KeyMode::RapidFire, A, None, 10, 50, false).unwrap_err().contains("layer"),
            "L1 key"
        );
        assert!(core.set_mode(6, &[0], KeyMode::RapidFire, A, None, 10, 50, false).is_err(), "no layer 6");
        core.turn(&mut host);
        assert_eq!(host.profile(), Some(&profile(100)), "refused edits change nothing");

        core.set_mode(3, &[A_KEY], KeyMode::RapidFire, A, None, 9999, 50, false).expect("an unused count is ignored");
        core.set_mode(3, &[F12], KeyMode::LightHeavy, A, Some(B), 1000, 0, false).expect("an unused time is ignored");
        core.set_mode(5, &[0], KeyMode::RapidFire, A, None, 10, 5, false).expect("the Fn layer's free keys take modes");
    }

    #[test]
    fn a_legacy_cover_key_is_shown_and_only_restored() {
        let mut cover = profile(100);
        cover.set(3, A_KEY, Field::Mode, 5).expect("a key");
        let (mut core, _) = core("cover");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&cover.to_hmc(), "a.hmc").expect("valid");
        core.confirm_pairing(FW.0).expect("confirmed");
        core.turn(&mut host);
        assert_eq!(core.shown_profile().and_then(|p| p.binding(3, A_KEY).ok()).map(|b| b.mode), Some(KeyMode::Cover));
        assert!(core.set_mode(3, &[A_KEY], KeyMode::Cover, A, Some(B), 10, 10, false).is_err());
        core.restore(3, &[A_KEY]).expect("restoring removes it");
        core.turn(&mut host);
        assert_eq!(host.profile(), Some(&profile(100)));
    }

    #[test]
    fn key_assignments_wait_for_syncing_and_a_pending_import() {
        let (mut core, _) = core("assign-listening");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        assert!(core.assign(3, &[F12], VOL_UP).unwrap_err().contains("syncs"), "listening");
        assert!(core.restore(3, &[F12]).unwrap_err().contains("syncs"), "listening");

        let (mut core, _, _) = active_core("assign-pending");
        core.import(&profile(300).to_hmc(), "b.hmc").expect("valid");
        assert!(core.assign(3, &[F12], VOL_UP).unwrap_err().contains("imported"));
        assert!(core.restore(3, &[F12]).unwrap_err().contains("imported"));
        core.discard_import();
        core.assign(3, &[F12], VOL_UP).expect("no import pending");
    }

    #[test]
    fn lighting_and_globals_are_queued_for_the_host_and_kept_in_the_profile() {
        let (mut core, mut host, dir) = active_core("lighting");
        core.set_lighting(2, [0x93, 10, 200, 128, 60]).expect("live");
        let mut globals = profile(100).globals();
        globals[3] ^= 1;
        core.set_global(GlobalEdit::Indicator(globals[3] != 0)).expect("live");
        assert!(core.set_lighting(6, [0; LIGHTING_SIZE]).is_err());
        assert!(core.set_global(GlobalEdit::AutoOff(61)).unwrap_err().contains("60 min"));

        let out = core.turn(&mut host);
        assert_eq!(out, Outgoing { lighting: true, globals: true, ..Outgoing::default() });
        assert_eq!(host.lighting()[2], Some([0x93, 10, 200, 128, 60]));
        assert_eq!(host.globals(), Some(&globals));
        let stored = Store::new(dir).load_profile();
        let Loaded::Ok(stored) = stored else { panic!("stored") };
        assert_eq!((stored.lighting(2), stored.globals()), (Ok([0x93, 10, 200, 128, 60]), globals));
        assert_eq!(core.turn(&mut host), Outgoing::default(), "sent once");
    }

    /// The keyboard reports a global block with `layer` and screen `page`.
    fn keyboard_switches(host: &mut Host, layer: u8, page: u8) -> [u8; GLOBALS_SIZE] {
        let mut globals = *host.globals().expect("reported");
        (globals[0], globals[8]) = (layer, page);
        let mut body = vec![cmd::GLOBALS];
        body.extend(globals);
        host.handle(&pkt(&body));
        globals
    }

    #[test]
    fn global_edits_change_only_their_bits_of_the_keyboards_block() {
        let (mut core, mut host, _) = active_core("global-patch");
        let edits = [
            (GlobalEdit::LightsOn(false), vec![(2, 0x05)]),
            (GlobalEdit::AutoOff(30), vec![(2, 0x1e)]),
            (GlobalEdit::Indicator(false), vec![(3, 0)]),
            (GlobalEdit::WinLock { layer: 2, locked: true }, vec![(7, 0x24)]),
        ];
        for (edit, expected) in edits {
            let before = *host.globals().expect("reported");
            core.set_global(edit).expect("live");
            assert!(core.turn(&mut host).globals, "{edit:?} is written");
            let after = *host.globals().expect("still there");
            let changed: Vec<_> = (0..GLOBALS_SIZE).filter(|&i| after[i] != before[i]).map(|i| (i, after[i])).collect();
            assert_eq!(changed, expected, "{edit:?}");
            assert_eq!(core.shown_profile().map(Profile::globals), Some(after), "the profile follows");
        }
    }

    #[test]
    fn global_edits_keep_the_layer_and_page_the_keyboard_switched_to() {
        let (mut core, mut host, dir) = active_core("global-stale");
        // The keyboard switches between the last turn and the command: the stored profile still has layer 0.
        core.set_global(GlobalEdit::LightsOn(false)).expect("live");
        let mut expected = keyboard_switches(&mut host, 3, 4);
        core.set_global(GlobalEdit::WinLock { layer: 0, locked: true }).expect("live");
        core.turn(&mut host);
        (expected[2], expected[7]) = (expected[2] & 0x7f, expected[7] | 1);
        assert_eq!(host.globals(), Some(&expected), "layer 3 and page 4 survive");
        let Loaded::Ok(stored) = Store::new(dir).load_profile() else { panic!("stored") };
        assert_eq!(stored.globals(), expected);
    }

    #[test]
    fn global_edits_wait_for_the_keyboards_report() {
        let (mut core, _) = core("global-not-live");
        let mut host = Host::new();
        for _ in 0..MIN_STABLE_HEARTBEATS {
            host.handle(&heartbeat(FW));
        }
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        core.turn(&mut host);
        core.confirm_pairing(FW.0).expect("confirmed");
        core.turn(&mut host);
        assert_eq!(host.mode(), Mode::Active);
        assert!(core.set_global(GlobalEdit::LightsOn(false)).unwrap_err().contains("reported"), "nothing reported yet");
        assert_eq!(core.turn(&mut host), Outgoing::default(), "nothing is built from the stored profile");
    }

    #[test]
    fn the_keyboard_is_switched_to_layers_0_to_4_only() {
        let (mut core, mut host, _) = active_core("switch-layer");
        keyboard_switches(&mut host, 1, 3);
        core.set_global(GlobalEdit::ActiveLayer(4)).expect("live");
        core.turn(&mut host);
        assert_eq!(host.globals().map(|g| (g[0], g[8])), Some((4, 3)), "the page stays");
        assert!(core.set_global(GlobalEdit::ActiveLayer(5)).unwrap_err().contains("Layer 6"), "not the Fn layer");
        assert!(core.set_global(GlobalEdit::ActiveLayer(9)).is_err());
        assert_eq!(core.turn(&mut host), Outgoing::default(), "refused edits are not sent");
    }

    #[test]
    fn socd_pairs_are_set_checked_and_cleared() {
        let (mut core, mut host, _) = active_core("socd");
        let pair = |keys| GlobalEdit::SocdPair { layer: 1, pair: 0, keys };
        core.set_global(pair(Some([A_KEY, 49]))).expect("A and D");
        core.turn(&mut host);
        assert_eq!(host.globals().map(|g| [g[13], g[14]]), Some([47, 49]));
        let other = |keys| GlobalEdit::SocdPair { layer: 1, pair: 1, keys };
        assert!(core.set_global(other(Some([32, 49]))).unwrap_err().contains("other pair"));
        assert!(core.set_global(other(Some([32, 32]))).unwrap_err().contains("two different"));
        assert!(core
            .set_global(GlobalEdit::SocdPair { layer: 3, pair: 0, keys: None })
            .unwrap_err()
            .contains("Layer 4"));
        core.set_global(pair(None)).expect("cleared");
        core.turn(&mut host);
        assert_eq!(host.globals().map(|g| [g[13], g[14]]), Some([0xff, 0xff]));
        assert_eq!(host.globals().map(|g| g[9..].to_vec()), Some(vec![0xff; 12]), "back to no pairs");
    }

    #[test]
    fn the_keyboards_own_lighting_changes_are_adopted() {
        let (mut core, mut host, dir) = active_core("adopt");
        host.handle(&pkt(&[cmd::LIGHTING, 4, 1, 2, 3, 4, 5]));
        let mut globals = vec![cmd::GLOBALS, 3];
        globals.extend([0; GLOBALS_SIZE - 1]);
        host.handle(&pkt(&globals));
        core.turn(&mut host);
        let Loaded::Ok(stored) = Store::new(dir.clone()).load_profile() else { panic!("stored") };
        assert_eq!((stored.lighting(4), stored.globals()[0]), (Ok([1, 2, 3, 4, 5]), 3));
        assert_eq!(Store::new(dir).load_pairing().map(|p| p.crcs), Some(stored.crcs()));
    }

    #[test]
    fn nothing_is_queued_while_listening_or_after_a_halt() {
        let (mut core, mut host, _) = active_core("halt");
        core.set_lighting(0, [1, 2, 3, 4, 5]).expect("live");
        host.handle(&heartbeat(FirmwareVersion([2, 5, 8])));
        assert_eq!(core.turn(&mut host), Outgoing::default());
        assert_eq!(core.attention, Some(Attention::Halted));
        assert!(core.set_lighting(0, [1, 2, 3, 4, 5]).is_err());
    }

    #[test]
    fn snapshots_are_emitted_on_change_only() {
        let (mut core, _) = core("emit");
        assert!(core.publish(Snapshot::default()).is_some(), "first");
        assert!(core.publish(Snapshot::default()).is_none(), "nothing changed");
        let listening = Snapshot { phase: Phase::Listening, heartbeats: 1, ..Snapshot::default() };
        assert!(core.publish(listening.clone()).is_some(), "phase change");
        assert!(core.publish(Snapshot { heartbeats: 2, ..listening.clone() }).is_some(), "next heartbeat");
        assert!(core.republish().is_none(), "repeat");
        core.import(&profile(100).to_hmc(), "a.hmc").expect("valid");
        let snapshot = core.republish().expect("a command changed the profile state");
        assert_eq!((snapshot.profile_rev, snapshot.pending_import.as_deref()), (1, Some("a.hmc")));
    }

    #[test]
    fn calibration_follows_the_connection() {
        let (mut core, _) = core("calibration");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        let before = core.publish(Snapshot::default()).expect("first");
        assert_eq!((before.calibration_rev, before.calibration_keys), (0, 0));
        assert!(core.calibration_view().iter().all(Option::is_none));

        let mut body = vec![cmd::CALIBRATION, 4, 2, 0x10, 0, 0x20, 0, 0xfe];
        body.resize(31, 0);
        host.handle(&pkt(&body));
        core.turn(&mut host);
        let after = core.publish(Snapshot::default()).expect("the table changed");
        assert_eq!((after.calibration_rev, after.calibration_keys), (1, 1));
        let view = core.calibration_view();
        assert_eq!(view.len(), NKEYS);
        assert_eq!(view[4], Some(CalibrationView { status: 2, rest: 0x10, bottom: 0x20, measured: false }));
        core.turn(&mut host);
        assert_eq!(core.calibration_rev, 1, "an unchanged table does not bump the revision");

        core.disconnected();
        assert_eq!(core.publish(Snapshot::default()).expect("emptied").calibration_keys, 0);
        assert!(core.calibration_view().iter().all(Option::is_none));
        assert_eq!(core.calibration_rev, 2);
    }

    fn measured_packet(key: u8, status: u8) -> Packet {
        let mut body = vec![cmd::CALIBRATION, key, status, 0x11, 0, 0x22, 0, 0xfe];
        body.resize(31, 0);
        pkt(&body)
    }

    #[test]
    fn calibration_is_started_and_stopped_only_while_live() {
        let (mut core, _) = core("calibrate-refused");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        assert!(core.start_calibration().unwrap_err().contains("syncs"), "listening");
        assert_eq!(core.turn(&mut host).calibration, None);

        let (mut core, mut host, _) = active_core("calibrate");
        core.start_calibration().expect("live");
        core.start_calibration().expect("already calibrating: nothing more is queued");
        assert!(core.publish(Snapshot::default()).expect("first").calibrating);
        assert!(core.set_global(GlobalEdit::LightsOn(false)).unwrap_err().contains("Stop calibration"));
        assert!(core.set_actuation(0, &[1], Actuation { init: 0, press: 50, release: 50 }).is_err());
        assert!(core.calibration_unsent());
        assert_eq!(core.turn(&mut host).calibration, Some(CalibrationCommand::Start));
        assert!(core.calibration_unsent(), "handed over, written before the next turn");
        assert_eq!(core.turn(&mut host).calibration, None, "sent once");
        assert!(!core.calibration_unsent());

        core.stop_calibration().expect("live");
        assert!(!core.publish(Snapshot::default()).expect("changed").calibrating);
        assert_eq!(core.turn(&mut host).calibration, Some(CalibrationCommand::Stop));
        assert_eq!(core.turn(&mut host).calibration, None);
        core.stop_calibration().expect("not calibrating: a no-op");
        assert_eq!(core.turn(&mut host).calibration, None, "no stop without a start");

        // A start that never reached the port is simply dropped.
        core.start_calibration().expect("live");
        core.stop_calibration().expect("live");
        assert_eq!(core.turn(&mut host).calibration, None);
        assert!(!core.calibration_unsent());
    }

    #[test]
    fn calibration_marks_the_keys_measured_in_this_run() {
        let (mut core, mut host, _) = active_core("calibrate-measured");
        host.handle(&measured_packet(3, 2));
        core.turn(&mut host);
        assert!(core.calibration_view().iter().flatten().all(|e| !e.measured), "not calibrating");

        core.start_calibration().expect("live");
        core.turn(&mut host);
        let rev = core.calibration_rev;
        host.handle(&measured_packet(3, 2));
        host.handle(&measured_packet(5, 1));
        core.turn(&mut host);
        assert!(core.calibration_rev > rev);
        let view = core.calibration_view();
        assert_eq!(view[3], Some(CalibrationView { status: 2, rest: 0x11, bottom: 0x22, measured: true }));
        assert_eq!(view[5].map(|e| (e.status, e.measured)), Some((1, true)), "a failed key is measured too");
        let rev = core.calibration_rev;
        host.handle(&measured_packet(3, 2));
        core.turn(&mut host);
        assert_eq!(core.calibration_rev, rev, "the same key with the same values changes nothing");

        core.stop_calibration().expect("live");
        core.turn(&mut host);
        assert!(core.calibration_view()[3].is_some_and(|e| e.measured), "after Stop the run's keys stay marked");
        core.start_calibration().expect("live");
        core.turn(&mut host);
        assert!(core.calibration_view().iter().flatten().all(|e| !e.measured), "a new run starts clean");
    }

    #[test]
    fn a_disconnect_or_a_halt_ends_calibration() {
        let (mut core, mut host, _) = active_core("calibrate-disconnect");
        core.start_calibration().expect("live");
        core.turn(&mut host);
        host.handle(&measured_packet(3, 2));
        core.turn(&mut host);
        core.start_calibration().expect("already calibrating");
        core.disconnected();
        let snapshot = core.publish(Snapshot::default()).expect("first");
        assert!(!snapshot.calibrating, "the keyboard discarded the run");
        assert!(!core.calibration_unsent());

        let (mut core, mut host, _) = active_core("calibrate-halt");
        core.start_calibration().expect("live");
        host.handle(&pkt(&[cmd::FIRMWARE_REQUEST]));
        assert_eq!(core.turn(&mut host).calibration, None, "a halted host sends nothing");
        assert!(!core.publish(Snapshot::default()).expect("first").calibrating);
        assert!(!core.calibration_unsent());
    }
    /// One turn, then what `serve` would write for the screen after it.
    fn screen_turn(core: &mut Core, host: &mut Host) -> Option<Packet> {
        core.turn(host).screen.and_then(|command| host.screen_packet(command))
    }

    fn screen_packet(body: &[u8]) -> Packet {
        pkt(&[&[cmd::SCREEN], body].concat())
    }

    const PIXELS: [u8; 16] = [0x40; 16];

    fn bmp() -> ScreenFile {
        screen_upload_file("bmp", 2, 2, 1, 0, false, &PIXELS).expect("valid")
    }

    #[test]
    fn images_from_the_window_become_still_files_or_gifs() {
        let refused = |ext, frames, delay, alpha, rgba: &[u8]| {
            screen_upload_file(ext, 2, 2, frames, delay, alpha, rgba).expect_err("refused")
        };
        assert!(refused("bmp", 1, 0, true, &PIXELS).contains("PNG"));
        assert!(refused("png", 2, 0, true, &[0; 32]).contains("Only GIFs"));
        assert!(refused("bmp", 1, 100, false, &PIXELS).contains("Only GIFs"));
        assert!(refused("gif", 1, 100, true, &PIXELS).contains("transparency"));
        assert!(refused("gif", 0, 100, false, &[]).contains("1 to 120"));
        assert!(refused("gif", 2, 100, false, &PIXELS).contains("bytes of pixels"));
        assert!(screen_upload_file("bmp", 241, 1, 1, 0, false, &[0; 964]).is_err());

        let gif = screen_upload_file("GIF", 2, 2, 3, 100, false, &[0x40; 48]).expect("a GIF");
        assert_eq!(gif.bytes(), ScreenFile::animated(2, 2, 3, 100, &[0x40; 48]).expect("valid").bytes());
        let (mut core, mut host, _) = active_core("screen-gif");
        core.start_screen_upload(gif).expect("live");
        assert_eq!(screen_turn(&mut core, &mut host).map(|p| p[1]), Some(0x02));
    }

    #[test]
    fn a_screen_upload_runs_only_while_live_and_locks_other_settings() {
        let (mut core, _) = core("screen-refused");
        let mut host = stable_host(FW);
        core.turn(&mut host);
        assert!(core.start_screen_upload(bmp()).unwrap_err().contains("syncs"), "listening");

        let (mut core, mut host, _) = active_core("screen");
        core.start_calibration().expect("live");
        assert!(core.start_screen_upload(bmp()).unwrap_err().contains("Stop calibration"));
        core.stop_calibration().expect("live");
        core.turn(&mut host);

        core.start_screen_upload(bmp()).expect("live");
        assert!(core.screen_running());
        assert!(core.start_screen_upload(bmp()).unwrap_err().contains("already"));
        assert!(core.start_calibration().unwrap_err().contains("screen upload"));
        assert!(core.set_global(GlobalEdit::LightsOn(false)).unwrap_err().contains("screen upload"));
        assert!(core.set_actuation(0, &[1], Actuation { init: 0, press: 50, release: 50 }).is_err());
        assert!(core.confirm_pairing(FW.0).unwrap_err().contains("screen upload"));
        let start = screen_turn(&mut core, &mut host).expect("the start");
        assert_eq!(&start[..6], &[cmd::SCREEN, 0x02, 0, 1, 0, 0], "256 bytes announced");
        assert!(core.screen_unsent(), "handed over, written before the next turn");
        assert_eq!(screen_turn(&mut core, &mut host), None, "sent once");
        assert!(!core.screen_unsent());

        // The keyboard is ready, pulls the file in chunks and says it is done; the host answers each request.
        assert_eq!(host.handle(&screen_packet(&[0x01])).map(|p| p[1]), Some(0x03));
        core.turn(&mut host);
        let view = core.publish(Snapshot::default()).and_then(|s| s.screen_upload).expect("an upload");
        assert_eq!((view.state, view.sent, view.total, view.idle_secs), (ScreenState::Sending, 0, 256, Some(0)));
        for offset in (0..256).step_by(24) {
            let n = u8::try_from((256 - offset).min(24)).expect("small");
            let offset = u8::try_from(offset).expect("small");
            assert_eq!(host.handle(&screen_packet(&[0x03, offset, 0, 0, 0, n])).map(|p| p[1]), Some(0x04));
        }
        assert_eq!(host.handle(&screen_packet(&[0x05])).map(|p| p[1]), Some(0x07));
        core.turn(&mut host);
        assert!(!core.screen_running());
        let view = core.publish(Snapshot::default()).and_then(|s| s.screen_upload).expect("an upload");
        assert_eq!((view.state, view.sent, view.idle_secs), (ScreenState::Done, 256, None));
        core.set_global(GlobalEdit::LightsOn(false)).expect("unlocked after the upload");
    }

    #[test]
    fn a_screen_upload_can_be_cancelled_and_started_again() {
        let (mut core, mut host, _) = active_core("screen-cancel");
        // A start that never reached the port is simply dropped.
        core.start_screen_upload(bmp()).expect("live");
        core.cancel_screen_upload();
        assert_eq!(screen_turn(&mut core, &mut host), None);
        assert!(!core.screen_unsent());
        assert_eq!(host.screen_upload(), None);

        core.start_screen_upload(screen_upload_file("jpeg", 2, 2, 1, 0, false, &PIXELS).expect("valid")).expect("live");
        screen_turn(&mut core, &mut host).expect("the start");
        host.handle(&screen_packet(&[0x01])).expect("the header");
        core.cancel_screen_upload();
        assert!(!core.screen_running());
        assert!(core.start_screen_upload(bmp()).unwrap_err().contains("being cancelled"));
        assert_eq!(screen_turn(&mut core, &mut host), Some(screen_packet(&[0x06])));
        assert_eq!(screen_turn(&mut core, &mut host), None, "sent once");
        core.cancel_screen_upload();
        assert_eq!(screen_turn(&mut core, &mut host), None, "nothing to cancel");
        assert_eq!(
            core.publish(Snapshot::default()).and_then(|s| s.screen_upload).map(|v| v.state),
            Some(ScreenState::Cancelled)
        );

        core.start_screen_upload(bmp()).expect("a new upload");
        assert_eq!(screen_turn(&mut core, &mut host).map(|p| p[1]), Some(0x02));
    }

    #[test]
    fn a_disconnect_or_a_halt_interrupts_a_screen_upload() {
        let (mut core, mut host, _) = active_core("screen-disconnect");
        core.start_screen_upload(bmp()).expect("live");
        screen_turn(&mut core, &mut host).expect("the start");
        core.disconnected();
        assert!(!core.screen_running());
        assert!(!core.screen_unsent());
        let view = core.publish(Snapshot::default()).and_then(|s| s.screen_upload).expect("kept");
        assert_eq!(view.state, ScreenState::Interrupted);

        let (mut core, mut host, _) = active_core("screen-halt");
        core.start_screen_upload(bmp()).expect("live");
        screen_turn(&mut core, &mut host).expect("the start");
        core.cancel_screen_upload();
        core.start_screen_upload(bmp()).unwrap_err();
        host.handle(&pkt(&[cmd::FIRMWARE_REQUEST]));
        assert_eq!(screen_turn(&mut core, &mut host), None, "a halted host sends nothing, not even the cancel");
        assert!(!core.screen_unsent());

        let (mut core, mut host, _) = active_core("screen-halt-running");
        core.start_screen_upload(bmp()).expect("live");
        screen_turn(&mut core, &mut host).expect("the start");
        host.handle(&pkt(&[cmd::FIRMWARE_REQUEST]));
        core.turn(&mut host);
        assert_eq!(
            core.publish(Snapshot::default()).and_then(|s| s.screen_upload).map(|v| v.state),
            Some(ScreenState::Interrupted)
        );
    }

    #[test]
    fn an_out_of_range_request_fails_the_upload() {
        let (mut core, mut host, _) = active_core("screen-failed");
        core.start_screen_upload(bmp()).expect("live");
        screen_turn(&mut core, &mut host).expect("the start");
        host.handle(&screen_packet(&[0x01])).expect("the header");
        assert_eq!(host.handle(&screen_packet(&[0x03, 0, 1, 0, 0, 24])), Some(screen_packet(&[0x06])));
        core.turn(&mut host);
        let view = core.publish(Snapshot::default()).and_then(|s| s.screen_upload).expect("kept");
        assert_eq!(view.state, ScreenState::Failed);
        assert!(view.error.expect("a reason").contains("offset 256"));
        assert!(!core.screen_running());
    }

    #[test]
    fn screen_progress_is_published_at_most_ten_times_a_second() {
        let (mut core, mut host, _) = active_core("screen-throttle");
        core.start_screen_upload(bmp()).expect("live");
        screen_turn(&mut core, &mut host).expect("the start");
        host.handle(&screen_packet(&[0x01])).expect("the header");
        core.turn(&mut host);
        let t0 = Instant::now();
        assert_eq!(core.screen_view(t0).map(|v| (v.state, v.sent)), Some((ScreenState::Sending, 0)));
        host.handle(&screen_packet(&[0x03, 0, 0, 0, 0, 24])).expect("a chunk");
        core.turn(&mut host);
        let soon = t0 + Duration::from_millis(50);
        assert_eq!(core.screen_view(soon).map(|v| v.sent), Some(0), "held back");
        let later = t0 + SCREEN_PROGRESS_PERIOD;
        assert_eq!(core.screen_view(later).map(|v| v.sent), Some(24), "then published");
        core.cancel_screen_upload();
        let view = core.screen_view(later + Duration::from_millis(1)).expect("an upload");
        assert_eq!(view.state, ScreenState::Cancelled, "a change of state is published at once");
    }
}
