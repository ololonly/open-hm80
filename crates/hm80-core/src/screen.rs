//! Still images and animated GIFs for the keyboard's 240×135 screen: the file the keyboard stores, and the upload the
//! [`crate::Host`] runs while active (`0x1D`).
//!
//! The upload is shaped like a firmware update (the host announces, the keyboard pulls chunks), but it shares no
//! code with the firmware path: `0x14` / `0x15` still halt the host, and nothing here builds a hello.
//!
//! Reference: `protocol.py:280-292` (`screen_file`, `pad256`), `protocol.py:429-452` (the exchange) and
//! `gui.py:99-140` (`convert_screen_image`: conversion, name and announced size).

use std::fmt;

use crate::constants::cmd;
use crate::packet::{pkt, Packet};

/// Screen width in pixels (`protocol.py:280`).
pub const SCREEN_WIDTH: u16 = 240;
/// Screen height in pixels (`protocol.py:280`).
pub const SCREEN_HEIGHT: u16 = 135;
/// The most file bytes one chunk reply carries: "32 - header(7) - checksum(1)" (`protocol.py:443`).
pub const SCREEN_CHUNK_MAX: u8 = 24;
/// The most frames a GIF can have (`protocol.py:280`). The reference refuses a longer GIF (`gui.py:111-112`).
pub const SCREEN_MAX_FRAMES: u16 = 120;

/// Header bytes before the pixels (`protocol.py:289-291`).
const HEADER_SIZE: usize = 41;
/// Bytes of the name field; the name is cut to one less (`protocol.py:289`).
const NAME_FIELD: usize = 20;

/// Why an image cannot become a screen file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenProblem {
    /// Width outside 1..=240.
    Width(u16),
    /// Height outside 1..=135.
    Height(u16),
    /// Frame count outside 1..=120.
    Frames(u16),
    /// The RGBA buffer is not width × height × 4 bytes for each frame.
    PixelBuffer {
        /// Bytes needed.
        expected: usize,
        /// Bytes given.
        actual: usize,
    },
    /// The name is empty or holds a NUL byte.
    Name,
    /// Not a PNG, JPG or BMP file.
    Format(String),
    /// A GIF given as a still image: GIFs go through [`ScreenFile::animated`].
    Animated,
    /// Transparency was asked for a format other than PNG, or not asked for a PNG. Like the reference, a PNG
    /// always carries an alpha byte per pixel and nothing else does (`gui.py:120`).
    Alpha,
}

impl fmt::Display for ScreenProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Width(w) => write!(f, "the image is {w} pixels wide; the screen takes 1 to {SCREEN_WIDTH}"),
            Self::Height(h) => write!(f, "the image is {h} pixels high; the screen takes 1 to {SCREEN_HEIGHT}"),
            Self::Frames(n) => {
                write!(f, "the GIF has {n} frames; the screen takes 1 to {SCREEN_MAX_FRAMES}")
            }
            Self::PixelBuffer { expected, actual } => {
                write!(f, "the image has {actual} bytes of pixels, {expected} were expected")
            }
            Self::Name => f.write_str("the image name is empty or holds a NUL byte"),
            Self::Format(ext) => write!(f, "\"{ext}\" files are not supported; use a PNG, JPG or BMP file"),
            Self::Animated => f.write_str("a GIF is sent as an animation, not as a still image"),
            Self::Alpha => f.write_str("transparency is sent for PNG files only"),
        }
    }
}

impl std::error::Error for ScreenProblem {}

fn pad256(n: usize) -> usize {
    n.div_ceil(256) * 256
}

/// RGBA (8 bits a channel) to the screen's pixels: RGB565 little-endian, followed by the alpha byte when `alpha`
/// (`gui.py:125-134`). The reference converts with Qt's `Format_RGB16`, which keeps the top bits of each channel;
/// this does the same.
fn pixels(rgba: &[u8], alpha: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 4 * if alpha { 3 } else { 2 });
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        let [r, g, b] = [r, g, b].map(u16::from);
        out.extend((((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)).to_le_bytes());
        if alpha {
            out.push(a);
        }
    }
    out
}

/// One screen file, as `screen_file(name, width, height, frames, delay_ms, alpha, pixels)` builds it
/// (`protocol.py:287-292`): `01 00 19 c0`, the name's UTF-8 cut to 19 bytes and padded to 20, then
/// `<HHHHBI` = width, height, frames, delay in ms (one for all frames), alpha, pixel byte count, then the sum of
/// those 37 bytes as a u32 LE, then the pixels of every frame back to back, all zero-padded to a multiple of 256.
/// Like the reference, the cut counts bytes, not characters.
///
/// # Errors
/// If the size is outside the screen, `frames` is outside 1..=120, the buffer is not `width × height × 4` RGBA bytes
/// for each frame, or the name is empty or holds a NUL byte.
pub fn screen_file(
    name: &str,
    width: u16,
    height: u16,
    frames: u16,
    delay_ms: u16,
    alpha: bool,
    rgba: &[u8],
) -> Result<Vec<u8>, ScreenProblem> {
    if !(1..=SCREEN_WIDTH).contains(&width) {
        return Err(ScreenProblem::Width(width));
    }
    if !(1..=SCREEN_HEIGHT).contains(&height) {
        return Err(ScreenProblem::Height(height));
    }
    if !(1..=SCREEN_MAX_FRAMES).contains(&frames) {
        return Err(ScreenProblem::Frames(frames));
    }
    let expected = usize::from(width) * usize::from(height) * 4 * usize::from(frames);
    if rgba.len() != expected {
        return Err(ScreenProblem::PixelBuffer { expected, actual: rgba.len() });
    }
    if name.is_empty() || name.contains('\0') {
        return Err(ScreenProblem::Name);
    }
    let pixels = pixels(rgba, alpha);
    let mut file = Vec::with_capacity(pad256(HEADER_SIZE + pixels.len()));
    file.extend([0x01, 0x00, 0x19, 0xc0]);
    let name = &name.as_bytes()[..name.len().min(NAME_FIELD - 1)];
    file.extend(name);
    file.resize(4 + NAME_FIELD, 0);
    file.extend(width.to_le_bytes());
    file.extend(height.to_le_bytes());
    file.extend(frames.to_le_bytes());
    file.extend(delay_ms.to_le_bytes());
    file.push(u8::from(alpha));
    // At most 240 × 135 × 3 × 120 bytes, so it fits.
    file.extend(u32::try_from(pixels.len()).unwrap_or(u32::MAX).to_le_bytes());
    let sum: u32 = file.iter().map(|&b| u32::from(b)).sum();
    file.extend(sum.to_le_bytes());
    debug_assert_eq!(file.len(), HEADER_SIZE);
    file.extend(pixels);
    file.resize(pad256(file.len()), 0);
    Ok(file)
}

/// An image ready to upload, built only by [`ScreenFile::still`] or [`ScreenFile::animated`], so the host only ever
/// sends a checked file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenFile {
    bytes: Vec<u8>,
    announce: u32,
}

impl ScreenFile {
    /// Convert a still image the way the reference does (`gui.py:99-140`) for a file with extension `ext`: named
    /// `user.<ext>` (`jpeg` becomes `jpg`), with an alpha byte per pixel for PNG only, announced as
    /// `pad256(41 + w·h·(3 for PNG, else 2))` (`gui.py:137-138`). For a still image that equals the file's length.
    /// A GIF is refused here: it goes through [`ScreenFile::animated`].
    ///
    /// The caller scales the image to fit the screen first; this does not scale.
    ///
    /// # Errors
    /// See [`ScreenProblem`].
    pub fn still(ext: &str, width: u16, height: u16, alpha: bool, rgba: &[u8]) -> Result<Self, ScreenProblem> {
        let ext = ext.to_ascii_lowercase().replace("jpeg", "jpg");
        match ext.as_str() {
            "png" | "jpg" | "bmp" => {}
            "gif" => return Err(ScreenProblem::Animated),
            _ => return Err(ScreenProblem::Format(ext)),
        }
        if alpha != (ext == "png") {
            return Err(ScreenProblem::Alpha);
        }
        let bytes = screen_file(&format!("user.{ext}"), width, height, 1, 0, alpha, rgba)?;
        let per_pixel = if ext == "png" { 3 } else { 2 };
        let announce = pad256(HEADER_SIZE + usize::from(width) * usize::from(height) * per_pixel);
        Ok(Self { bytes, announce: u32::try_from(announce).unwrap_or(u32::MAX) })
    }

    /// Convert a GIF the way the reference does (`gui.py:99-140`): `frames` frames of `width × height` RGBA pixels
    /// back to back, all the same size, already scaled to fit; one delay for all of them (the reference takes the
    /// first frame's delay that is not zero, else 0); no alpha; named `user.gif`. Announced as
    /// `pad256(41 + w·h·frames·3)` (`gui.py:137-138`: "The app announces GIFs as if they had an alpha byte per
    /// pixel; copy that exactly"), which is more than the file holds. The file header the keyboard gets next carries
    /// the file's real length, and chunk requests are bounded by it.
    ///
    /// # Errors
    /// See [`ScreenProblem`].
    pub fn animated(width: u16, height: u16, frames: u16, delay_ms: u16, rgba: &[u8]) -> Result<Self, ScreenProblem> {
        let bytes = screen_file("user.gif", width, height, frames, delay_ms, false, rgba)?;
        let announce = pad256(HEADER_SIZE + usize::from(width) * usize::from(height) * usize::from(frames) * 3);
        Ok(Self { bytes, announce: u32::try_from(announce).unwrap_or(u32::MAX) })
    }

    /// The whole file, padded.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The size the start packet announces.
    #[must_use]
    pub fn announce(&self) -> u32 {
        self.announce
    }
}

/// What the app can ask of an upload. Each is sent only by an active host, through [`crate::Host::screen_packet`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenCommand {
    /// `1D 02 <u32 announce>`: start uploading this file. Refused while another upload runs.
    Start(ScreenFile),
    /// `1D 06`: cancel the running upload. Nothing is sent if none runs.
    Cancel,
}

/// Where an upload stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenUploadState {
    /// Announced; the keyboard erases its storage and then says it is ready (`1D 01`).
    Waiting,
    /// The file header went out; the keyboard pulls chunks.
    Sending,
    /// The keyboard said the file is complete (`1D 05`) and the host ended the upload (`1D 07`).
    Done,
    /// The host sent a cancel (`1D 06`).
    Cancelled,
    /// The keyboard asked for bytes outside the file, or for a chunk before the file header. The host answered
    /// with a cancel (`1D 06`) instead of any data.
    Failed {
        /// The offset asked for.
        offset: u32,
        /// The length asked for (before clamping to 24).
        length: u8,
    },
}

impl ScreenUploadState {
    /// Whether the upload still runs.
    #[must_use]
    pub fn running(self) -> bool {
        matches!(self, Self::Waiting | Self::Sending)
    }
}

/// Progress of the upload of this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenProgress {
    /// Where it stands.
    pub state: ScreenUploadState,
    /// The end of the furthest chunk sent, in bytes.
    pub sent: usize,
    /// The file's length.
    pub total: usize,
    /// Chunk requests answered so far.
    pub requests: u64,
}

/// An upload owned by an active host session; it ends with the session.
#[derive(Debug)]
pub(crate) struct Upload {
    file: ScreenFile,
    header_sent: bool,
    progress: ScreenProgress,
}

impl Upload {
    pub(crate) fn progress(&self) -> &ScreenProgress {
        &self.progress
    }

    /// Start: the upload and `1D 02 <u32 announce>` (`protocol.py:430-433`).
    pub(crate) fn start(file: ScreenFile) -> (Self, Packet) {
        let mut body = vec![cmd::SCREEN, 0x02];
        body.extend(file.announce.to_le_bytes());
        let progress =
            ScreenProgress { state: ScreenUploadState::Waiting, sent: 0, total: file.bytes.len(), requests: 0 };
        (Self { file, header_sent: false, progress }, pkt(&body))
    }

    /// Cancel: `1D 06` (`protocol.py:435-437`), only while running.
    pub(crate) fn cancel(&mut self) -> Option<Packet> {
        if !self.progress.state.running() {
            return None;
        }
        self.progress.state = ScreenUploadState::Cancelled;
        Some(pkt(&[cmd::SCREEN, 0x06]))
    }

    /// A `0x1D` packet from the keyboard while running (`protocol.py:439-452`).
    pub(crate) fn handle(&mut self, p: &Packet) -> Option<Packet> {
        if !self.progress.state.running() {
            return None;
        }
        match p[1] {
            // Ready (01) or file done (05): the header of the one file, then the end.
            0x01 | 0x05 if !self.header_sent => {
                self.header_sent = true;
                self.progress.state = ScreenUploadState::Sending;
                let mut body = vec![cmd::SCREEN, 0x03];
                body.extend(&self.file.bytes[4..4 + NAME_FIELD]);
                body.extend(u32::try_from(self.file.bytes.len()).unwrap_or(u32::MAX).to_le_bytes());
                Some(pkt(&body))
            }
            0x01 | 0x05 => {
                self.progress.state = ScreenUploadState::Done;
                Some(pkt(&[cmd::SCREEN, 0x07]))
            }
            // Chunk request: u32 offset, u8 length.
            0x03 => {
                let offset = u32::from_le_bytes([p[2], p[3], p[4], p[5]]);
                let n = p[6].min(SCREEN_CHUNK_MAX);
                let start = usize::try_from(offset).unwrap_or(usize::MAX);
                let end = start.saturating_add(usize::from(n));
                if !self.header_sent || n == 0 || end > self.file.bytes.len() {
                    // The reference would slice past the end and send zeros (`protocol.py:445`). Here the upload
                    // ends: a cancel takes the keyboard out of the transfer instead of leaving it waiting.
                    self.progress.state = ScreenUploadState::Failed { offset, length: p[6] };
                    return Some(pkt(&[cmd::SCREEN, 0x06]));
                }
                self.progress.sent = self.progress.sent.max(end);
                self.progress.requests += 1;
                let mut body = vec![cmd::SCREEN, 0x04];
                body.extend(&p[2..6]);
                body.push(n);
                body.extend(&self.file.bytes[start..end]);
                Some(pkt(&body))
            }
            _ => None,
        }
    }
}
