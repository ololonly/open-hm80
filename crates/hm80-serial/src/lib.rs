//! Listen-only serial transport for the HM80: find the keyboard's port, open it, and feed what it sends into
//! a [`Host`] in listen mode. Nothing here writes to the port.

use std::fmt;
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::time::Duration;

use hm80_core::{Host, PacketReader, USB_PRODUCT_ID, USB_VENDOR_ID};
use serialport::{SerialPort, SerialPortType};

/// What to do with the DTR and RTS control lines after opening the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// Leave them as `serialport` and the OS leave them. On Windows `serialport` 4.10 opens with
    /// `DTR_CONTROL_DISABLE` and `RTS_CONTROL_DISABLE`, so both end up deasserted.
    Untouched,
    /// Assert DTR.
    Dtr,
    /// Assert DTR and RTS, like the web prototype.
    DtrRts,
}

/// Why the keyboard could not be reached.
#[derive(Debug)]
pub enum Error {
    /// No HM80 is attached.
    NoDevice,
    /// The port exists but could not be opened, most likely because the stock HM Driver holds it.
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

/// Open the port found by [`find_port`] and set the control lines.
///
/// # Errors
/// [`Error::Busy`] if the port can not be opened, [`Error::Io`] if setting the lines fails.
pub fn open(port_name: &str, lines: Lines) -> Result<Box<dyn SerialPort>, Error> {
    // serialport reports both "access denied" and "not found" as NoDevice on Windows. The port was just
    // listed, so it is taken as busy; a device unplugged in between is reported as busy once.
    let mut port =
        serialport::new(port_name, 115_200).timeout(Duration::from_millis(200)).open().map_err(|e| match e.kind() {
            serialport::ErrorKind::NoDevice => Error::Busy(e),
            _ => e.into(),
        })?;
    if lines != Lines::Untouched {
        port.write_data_terminal_ready(true)?;
    }
    if lines == Lines::DtrRts {
        port.write_request_to_send(true)?;
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use hm80_core::{cmd, FirmwareVersion, Mode, Packet};
    use std::io::Write;

    struct Fake {
        chunks: Vec<io::Result<Vec<u8>>>,
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.chunks.is_empty() {
                return Ok(0);
            }
            let data = self.chunks.remove(0)?;
            buf[..data.len()].copy_from_slice(&data);
            Ok(data.len())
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

    fn heartbeat(key: u8, depth_um: i16) -> Packet {
        let mut body = [0; 31];
        body[0] = cmd::HEARTBEAT;
        body[1..5].copy_from_slice(b"m14a");
        body[6..9].copy_from_slice(&[2, 5, 9]);
        body[10] = key;
        body[11] = 1;
        body[12..14].copy_from_slice(&depth_um.to_le_bytes());
        hm80_core::pkt(&body)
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
