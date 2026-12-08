//! Serial transport for the HM80: find the keyboard's port, open it, and feed what it sends into a [`Host`].
//!
//! [`listen`] only reads. [`serve`] also writes, and only packets the `Host` produced: its replies, which it
//! gives only after an explicit [`Host::activate`], and the setting packets it builds only while active.

use std::fmt;
use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::time::Duration;

use hm80_core::{CalibrationCommand, Host, Packet, PacketReader, ScreenCommand, USB_PRODUCT_ID, USB_VENDOR_ID};
use serialport::{SerialPort, SerialPortType};

/// Why the keyboard could not be reached.
#[derive(Debug)]
pub enum Error {
    /// No HM80 is attached.
    NoDevice,
    /// The port exists but could not be opened, most likely because the stock HM Driver holds it (confirmed on hardware).
    Busy(serialport::Error),
    /// Any other failure.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDevice => f.write_str("no HM80 is attached"),
            Self::Busy(e) => write!(f, "the HM80's port is in use by another program: {e}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<serialport::Error> for Error {
    fn from(e: serialport::Error) -> Self {
        Self::Io(e.into())
    }
}

/// Name of the HM80's serial port, such as `COM5`.
///
/// # Errors
/// [`Error::NoDevice`] if no port has the HM80's USB VID/PID, [`Error::Io`] if ports can not be listed.
pub fn find_port() -> Result<String, Error> {
    serialport::available_ports()?
        .into_iter()
        .find(|p| {
            matches!(&p.port_type, SerialPortType::UsbPort(usb) if usb.vid == USB_VENDOR_ID && usb.pid == USB_PRODUCT_ID)
        })
        .map(|p| p.port_name)
        .ok_or(Error::NoDevice)
}

/// Open the named port (see [`find_port`]) at 115200 baud and assert DTR, and only DTR.
///
/// # Errors
/// [`Error::Busy`] if the port can not be opened, [`Error::Io`] if asserting DTR fails.
pub fn open(port_name: &str) -> Result<Box<dyn SerialPort>, Error> {
    // serialport reports both "access denied" and "not found" as NoDevice on Windows. The port was just
    // listed, so it is taken as busy; a device unplugged in between is reported as busy once. Verified on
    // hardware: the stock HM Driver holding the port gives Busy.
    let mut port =
        serialport::new(port_name, 115_200).timeout(Duration::from_millis(200)).open().map_err(|e| match e.kind() {
            serialport::ErrorKind::NoDevice => Error::Busy(e),
            _ => e.into(),
        })?;
    // The keyboard stays silent without DTR (verified on firmware 2.5.9); serialport leaves it disabled on Windows.
    port.write_data_terminal_ready(true)?;
    Ok(port)
}

/// Read packets until the stream fails, ends, or `observe` breaks, feeding them to a fresh [`Host`] in listen
/// mode. `observe` runs after every read, including reads that timed out, so it can stop a silent loop.
///
/// Only [`Read`] is required, so the loop has no way to write. Reconnect with a new call: it starts a new
/// `Host` and `PacketReader`.
///
/// # Errors
/// The I/O error that ended the loop, for example the device being unplugged. Read timeouts are not errors.
pub fn listen(mut port: impl Read, mut observe: impl FnMut(&Host) -> ControlFlow<()>) -> io::Result<()> {
    let mut host = Host::new();
    let mut reader = PacketReader::new();
    let mut buf = [0; 4096];
    loop {
        match port.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                for packet in reader.push(&buf[..n]) {
                    let reply = host.handle(&packet);
                    debug_assert!(reply.is_none(), "a listening host never replies");
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
            Err(e) => return Err(e),
        }
        if observe(&host).is_break() {
            return Ok(());
        }
    }
}

/// Setting packets the caller of [`serve`] wants written after its turn. Each is built by the [`Host`] from
/// what was recorded with [`Host::set_lighting`] / [`Host::set_globals`], and only if the host is active.
///
/// A screen upload's chunk replies are not here: they are ordinary replies to the keyboard's requests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outgoing {
    /// Write all six lighting structs ([`Host::lighting_packets`]).
    pub lighting: bool,
    /// Write the global settings block ([`Host::globals_packet`]).
    pub globals: bool,
    /// Start or stop calibration ([`Host::calibration_packet`]).
    pub calibration: Option<CalibrationCommand>,
    /// Start or cancel a screen upload ([`Host::screen_packet`]).
    pub screen: Option<ScreenCommand>,
}

/// Like [`listen`], but the connection may become active: `turn` gets `&mut Host` after every read (timeouts
/// included), so it can activate it, replace its profile or record setting changes, and says which setting
/// packets to write. The `Host` starts in listen mode and writes nothing until `turn` activates it.
///
/// # Errors
/// The read or write error that ended the loop. Reconnect with a new call: it starts a new `Host`.
pub fn serve(
    mut port: impl Read + Write,
    mut turn: impl FnMut(&mut Host) -> ControlFlow<(), Outgoing>,
) -> io::Result<()> {
    let mut host = Host::new();
    let mut reader = PacketReader::new();
    let mut buf = [0; 4096];
    loop {
        match port.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                for packet in reader.push(&buf[..n]) {
                    if let Some(reply) = host.handle(&packet) {
                        send(&mut port, &reply)?;
                    }
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
            Err(e) => return Err(e),
        }
        let ControlFlow::Continue(out) = turn(&mut host) else { return Ok(()) };
        if out.lighting {
            for packet in host.lighting_packets().iter().flatten() {
                send(&mut port, packet)?;
            }
        }
        if out.globals {
            if let Some(packet) = host.globals_packet() {
                send(&mut port, &packet)?;
            }
        }
        if let Some(packet) = out.calibration.and_then(|command| host.calibration_packet(command)) {
            send(&mut port, &packet)?;
        }
        if let Some(packet) = out.screen.and_then(|command| host.screen_packet(command)) {
            send(&mut port, &packet)?;
        }
    }
}

/// The only place in the workspace that writes to the keyboard, and it only takes packets a [`Host`] built.
fn send(port: &mut impl Write, packet: &Packet) -> io::Result<()> {
    port.write_all(packet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hm80_core::{
        cmd, Field, FirmwareVersion, Mode, Packet, Profile, ScreenFile, LAYERS, MIN_STABLE_HEARTBEATS, PACKET_SIZE,
    };

    struct Fake {
        chunks: Vec<io::Result<Vec<u8>>>,
    }

    fn next_chunk(chunks: &mut Vec<io::Result<Vec<u8>>>, buf: &mut [u8]) -> io::Result<usize> {
        if chunks.is_empty() {
            return Ok(0);
        }
        let data = chunks.remove(0)?;
        buf[..data.len()].copy_from_slice(&data);
        Ok(data.len())
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            next_chunk(&mut self.chunks, buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!("the listen loop wrote to the port");
        }
        fn flush(&mut self) -> io::Result<()> {
            panic!("the listen loop flushed the port");
        }
    }

    /// A port that records what is written, or fails every write with `fail`.
    struct Recorder {
        chunks: Vec<io::Result<Vec<u8>>>,
        written: Vec<u8>,
        fail: Option<io::ErrorKind>,
    }

    impl Recorder {
        fn new(chunks: Vec<Vec<u8>>) -> Self {
            Self { chunks: chunks.into_iter().map(Ok).collect(), written: Vec::new(), fail: None }
        }
    }

    impl Read for Recorder {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            next_chunk(&mut self.chunks, buf)
        }
    }

    impl Write for Recorder {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if let Some(kind) = self.fail {
                return Err(io::Error::new(kind, "write failed"));
            }
            self.written.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn heartbeat_from(firmware: [u8; 3], key: u8, depth_um: i16) -> Packet {
        let mut body = [0; 31];
        body[0] = cmd::HEARTBEAT;
        body[1..5].copy_from_slice(b"m14a");
        body[6..9].copy_from_slice(&firmware);
        body[10] = key;
        body[11] = 1;
        body[12..14].copy_from_slice(&depth_um.to_le_bytes());
        hm80_core::pkt(&body)
    }

    fn heartbeat(key: u8, depth_um: i16) -> Packet {
        heartbeat_from([2, 5, 9], key, depth_um)
    }

    fn profile() -> Profile {
        let mut p = Profile::from_hmc(include_bytes!("../../hm80-core/assets/factory.m14.hmc")).expect("fixture");
        p.set(1, 32, Field::Press, 15).expect("a real key");
        p
    }

    /// Enough heartbeats to activate, then the keyboard's lighting and globals push, in one read.
    fn greeting(firmware: [u8; 3]) -> Vec<u8> {
        let p = profile();
        let mut bytes: Vec<u8> = (0..MIN_STABLE_HEARTBEATS).flat_map(|_| heartbeat_from(firmware, 0xff, 0)).collect();
        for layer in 0..LAYERS {
            let mut body = vec![cmd::LIGHTING, u8::try_from(layer).expect("small")];
            body.extend(p.lighting(layer).expect("a layer"));
            bytes.extend(hm80_core::pkt(&body));
        }
        let mut body = vec![cmd::GLOBALS];
        body.extend(p.globals());
        bytes.extend(hm80_core::pkt(&body));
        bytes
    }

    /// Activates as soon as the host allows it and asks for both setting packets on every turn.
    fn eager(host: &mut Host) -> ControlFlow<(), Outgoing> {
        if host.mode() == Mode::Listen && host.activation_blocker().is_none() {
            host.activate(profile()).expect("no blocker");
        }
        ControlFlow::Continue(Outgoing { lighting: true, globals: true, ..Outgoing::default() })
    }

    fn packets(bytes: &[u8]) -> Vec<Packet> {
        bytes.as_chunks::<PACKET_SIZE>().0.to_vec()
    }

    #[test]
    fn serve_writes_nothing_while_listening() {
        let pull = hm80_core::pkt(&[cmd::PULL_RECORD, 0, 0]);
        let mut chunks: Vec<io::Result<Vec<u8>>> = vec![Ok(greeting([2, 5, 9]))];
        chunks.extend((0..5).map(|_| Ok([heartbeat(3, 100), pull].concat())));
        let mut turns = 0;
        // Fake panics on any write.
        serve(Fake { chunks }, |host| {
            turns += 1;
            assert_eq!(host.mode(), Mode::Listen);
            host.set_lighting(0, [1, 2, 3, 4, 5]);
            ControlFlow::Continue(Outgoing {
                lighting: true,
                globals: true,
                calibration: Some(CalibrationCommand::Start),
                screen: Some(if turns % 2 == 0 { ScreenCommand::Cancel } else { ScreenCommand::Start(image()) }),
            })
        })
        .expect("the stream ends cleanly");
        assert_eq!(turns, 6);
    }

    #[test]
    fn serve_answers_with_the_keyboards_version_and_the_profiles_crcs() {
        let firmware = [2, 5, 7];
        let mut port = Recorder::new(vec![
            (0..MIN_STABLE_HEARTBEATS).flat_map(|_| heartbeat_from(firmware, 0xff, 0)).collect(),
            heartbeat_from(firmware, 0xff, 0).to_vec(),
        ]);
        serve(&mut port, |host| {
            if host.mode() == Mode::Listen && host.activation_blocker().is_none() {
                host.activate(profile()).expect("no blocker");
            }
            ControlFlow::Continue(Outgoing::default())
        })
        .expect("the stream ends cleanly");
        let written = packets(&port.written);
        assert_eq!(written.len(), 1, "one hello for the one heartbeat after activation");
        let hello = written[0];
        assert_eq!((hello[0], &hello[1..4]), (cmd::HEARTBEAT, &firmware[..]));
        let crcs: Vec<u8> = profile().crcs().iter().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(&hello[4..28], &crcs[..]);
        assert_eq!(hello[31], hm80_core::checksum(&hello));
    }

    #[test]
    fn serve_answers_a_record_pull_from_the_profile() {
        let mut port = Recorder::new(vec![greeting([2, 5, 9]), hm80_core::pkt(&[cmd::PULL_RECORD, 1, 32]).to_vec()]);
        serve(&mut port, |host| {
            let _ = eager(host); // activate, but ask for no setting packets
            ControlFlow::Continue(Outgoing::default())
        })
        .expect("the stream ends cleanly");
        let mut body = vec![cmd::PULL_RECORD, 1, 32];
        body.extend(profile().record(1, 32).expect("a real key"));
        assert_eq!(packets(&port.written), [hm80_core::pkt(&body)]);
    }

    #[test]
    fn serve_goes_silent_after_a_firmware_request_or_an_identity_change() {
        let stops = [
            hm80_core::pkt(&[cmd::FIRMWARE_REQUEST, b'm', b'1', b'4', b'a']),
            hm80_core::pkt(&[cmd::FIRMWARE_CHUNK, 0, 0, 0, 0, 25]),
            heartbeat_from([2, 5, 8], 0xff, 0),
        ];
        for stop in stops {
            let after = [heartbeat(0xff, 0), hm80_core::pkt(&[cmd::PULL_RECORD, 0, 0])].concat();
            let mut port = Recorder::new(vec![greeting([2, 5, 9]), stop.to_vec(), after.clone(), after]);
            serve(&mut port, eager).expect("the stream ends cleanly");
            // Activation in the first turn writes the six lighting packets and the globals packet, once.
            let written = packets(&port.written);
            assert_eq!(written.len(), LAYERS + 1, "nothing after {:02x}", stop[0]);
            assert!(written[..LAYERS].iter().all(|p| p[0] == cmd::LIGHTING));
            assert_eq!(written[LAYERS][0], cmd::GLOBALS);
        }
    }

    #[test]
    fn serve_writes_a_calibration_command_once_after_the_turn() {
        let mut port = Recorder::new(vec![greeting([2, 5, 9]), heartbeat(0xff, 0).to_vec()]);
        let mut turns = 0;
        serve(&mut port, |host| {
            turns += 1;
            let _ = eager(host);
            let calibration = match turns {
                1 => Some(CalibrationCommand::Start),
                _ => Some(CalibrationCommand::Stop),
            };
            ControlFlow::Continue(Outgoing { calibration, ..Outgoing::default() })
        })
        .expect("the stream ends cleanly");
        let written = packets(&port.written);
        assert_eq!(written[0], hm80_core::pkt(&[cmd::CALIBRATION, 1]), "the first turn's start, before any hello");
        assert_eq!(written[1][0], cmd::HEARTBEAT, "the hello for the second read's heartbeat");
        assert_eq!(written[2..], [hm80_core::pkt(&[cmd::CALIBRATION, 0])], "then that turn's stop");
    }

    fn image() -> ScreenFile {
        ScreenFile::still("bmp", 2, 2, false, &[0x80; 16]).expect("valid")
    }

    fn screen(body: &[u8]) -> Vec<u8> {
        hm80_core::pkt(&[&[cmd::SCREEN], body].concat()).to_vec()
    }

    #[test]
    fn serve_writes_a_screen_upload_through_the_one_reply_path() {
        let mut port = Recorder::new(vec![
            greeting([2, 5, 9]),
            screen(&[0x01]),
            [screen(&[0x03, 0, 0, 0, 0, 24]), screen(&[0x03, 248, 0, 0, 0, 8])].concat(),
            screen(&[0x05]),
            screen(&[0x01]),
        ]);
        let mut turns = 0;
        serve(&mut port, |host| {
            turns += 1;
            let _ = eager(host);
            let screen = (turns == 1).then(|| ScreenCommand::Start(image()));
            ControlFlow::Continue(Outgoing { screen, ..Outgoing::default() })
        })
        .expect("the stream ends cleanly");
        let file = image();
        let written: Vec<Vec<u8>> = packets(&port.written).iter().map(|p| p[..31].to_vec()).collect();
        let body = |parts: &[&[u8]]| {
            let mut b = parts.concat();
            b.resize(31, 0);
            b
        };
        assert_eq!(
            written,
            [
                body(&[&[cmd::SCREEN, 0x02], &256u32.to_le_bytes()]),
                body(&[&[cmd::SCREEN, 0x03], &file.bytes()[4..24], &256u32.to_le_bytes()]),
                body(&[&[cmd::SCREEN, 0x04, 0, 0, 0, 0, 24], &file.bytes()[..24]]),
                body(&[&[cmd::SCREEN, 0x04, 248, 0, 0, 0, 8], &file.bytes()[248..]]),
                body(&[&[cmd::SCREEN, 0x07]]),
            ],
            "start after the first turn, then one reply per request, and nothing after the end"
        );
    }

    #[test]
    fn write_error_ends_the_serve_loop() {
        let mut port = Recorder::new(vec![greeting([2, 5, 9]), heartbeat(0xff, 0).to_vec()]);
        port.fail = Some(io::ErrorKind::BrokenPipe);
        let err = serve(&mut port, eager).expect_err("a failed write ends the loop");
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn listens_without_writing() {
        let (a, b) = (heartbeat(7, 1500), heartbeat(9, 2000));
        let mut fake = Fake {
            chunks: vec![
                Ok(a[..10].to_vec()),
                Err(io::Error::new(io::ErrorKind::TimedOut, "timeout")),
                Ok([&a[10..], &b[..]].concat()),
            ],
        };
        let mut seen = Vec::new();
        listen(&mut fake, |host| {
            assert_eq!(host.mode(), Mode::Listen);
            seen.push((host.heartbeats(), host.identity(), host.realtime()));
            ControlFlow::Continue(())
        })
        .expect("the stream ends cleanly");

        assert_eq!(seen.len(), 3, "observed after every read, timeouts included");
        assert_eq!(seen[1].0, 0);
        let (heartbeats, identity, realtime) = seen[2];
        assert_eq!(heartbeats, 2);
        let identity = identity.expect("identity known");
        assert_eq!((&identity.model, identity.firmware), (b"m14a", FirmwareVersion([2, 5, 9])));
        let realtime = realtime.expect("live travel known");
        assert_eq!((realtime.key, realtime.depth_um, realtime.triggered), (9, 2000, true));
    }

    #[test]
    fn io_error_ends_the_loop() {
        let fake = Fake {
            chunks: vec![Ok(heartbeat(0, 0).to_vec()), Err(io::Error::new(io::ErrorKind::PermissionDenied, "gone"))],
        };
        let err = listen(fake, |_| ControlFlow::Continue(())).expect_err("a real error ends the loop");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }
}
