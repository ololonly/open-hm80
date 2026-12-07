//! Listen to the HM80 and print what it reports. Never writes to the keyboard.
//!
//! ```text
//! cargo run -p hm80-serial --example listen -- --lines none|dtr|dtr-rts [--seconds N]
//! ```

use std::ops::ControlFlow;
use std::time::{Duration, Instant};
use std::{env, process, thread};

use hm80_serial::{find_port, listen, open, Error, Lines};

fn usage() -> ! {
    eprintln!("usage: listen --lines none|dtr|dtr-rts [--seconds N]");
    process::exit(2);
}

fn main() {
    let mut lines = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--lines", Some(v)) => {
                lines = Some(match v.as_str() {
                    "none" => Lines::Untouched,
                    "dtr" => Lines::Dtr,
                    "dtr-rts" => Lines::DtrRts,
                    _ => usage(),
                });
            }
            ("--seconds", Some(v)) => {
                let seconds = v.parse().unwrap_or_else(|_| usage());
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(seconds));
                    println!("{seconds} s elapsed, exiting");
                    process::exit(0);
                });
            }
            _ => usage(),
        }
    }
    let lines = lines.unwrap_or_else(|| usage());

    let mut last_status = String::new();
    loop {
        let status = match find_port().and_then(|name| open(&name, lines).map(|port| (name, port))) {
            Ok((name, port)) => {
                println!("found {name}, opened with lines {lines:?}");
                last_status.clear();
                match listen(port, observer()) {
                    Ok(()) => "port closed".to_owned(),
                    Err(e) => format!("disconnected: {e}"),
                }
            }
            Err(Error::NoDevice) => "no HM80 found, waiting".to_owned(),
            Err(e @ Error::Busy(_)) => {
                format!("{e}\nclose HM Driver, including its tray icon; retrying")
            }
            Err(e) => format!("error: {e}; retrying"),
        };
        if status != last_status {
            println!("{status}");
            last_status = status;
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn observer() -> impl FnMut(&hm80_core::Host) -> ControlFlow<()> {
    let mut identity = None;
    let mut realtime = None;
    let mut firmware_requests = 0;
    let mut halt = None;
    let mut last_count = Instant::now();
    move |host| {
        if host.identity() != identity {
            identity = host.identity();
            if let Some(id) = identity {
                println!("model {}, firmware {}", String::from_utf8_lossy(&id.model), id.firmware);
            }
        }
        if host.firmware_requests() != firmware_requests {
            firmware_requests = host.firmware_requests();
            println!("!!! the keyboard asked for a firmware image ({firmware_requests} requests, none answered)");
        }
        if host.halt() != halt {
            halt = host.halt();
            println!("!!! host halted: {halt:?}");
        }
        if let Some(rt) = host.realtime().filter(|rt| Some(*rt) != realtime) {
            println!("key {:3}  depth {:5} um  triggered {}", rt.key, rt.depth_um, rt.triggered);
        }
        realtime = host.realtime();
        if last_count.elapsed() >= Duration::from_secs(1) {
            last_count = Instant::now();
            println!("heartbeats: {}", host.heartbeats());
        }
        ControlFlow::Continue(())
    }
}
