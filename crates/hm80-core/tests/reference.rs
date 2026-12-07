//! Cross-checks against vectors produced by the Python reference implementation
//! (`scripts/gen_fixtures.py`, shared with the TypeScript suite), plus the safety rules of the host.

use hm80_core::{
    cmd, pkt, ActivationBlocker, Actuation, ActuationProblem, Field, FirmwareVersion, HaltReason, Host, Mode, Packet,
    PacketReader, Profile, ProfileError, Realtime, LAYERS, MIN_STABLE_HEARTBEATS, PROFILE_SIZE,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn fixtures() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("fixtures are readable")).expect("fixtures parse")
}

/// The profile of a keyboard that was never customized, extracted by the reference implementation from the
/// official hm-mag 2.5.9 app. A test fixture only: the library has no factory profile, so no app built on it
/// can fall back to one.
fn factory() -> Profile {
    Profile::from_hmc(include_bytes!("../assets/factory.m14.hmc")).expect("the factory fixture is valid")
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").expect("writing to a String cannot fail");
        hex
    })
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digit pair")).collect()
}

fn packet(fx: &Value, name: &str) -> Packet {
    from_hex(fx[name].as_str().expect("fixture is a string")).try_into().expect("fixture is one packet")
}

fn u32s(value: &Value) -> Vec<u32> {
    value
        .as_array()
        .expect("fixture is an array")
        .iter()
        .map(|v| u32::try_from(v.as_u64().expect("fixture is a number")).expect("fixture fits 32 bits"))
        .collect()
}

fn heartbeat_from(firmware: [u8; 3], model: [u8; 4]) -> Packet {
    let mut body = [0; 31];
    body[0] = cmd::HEARTBEAT;
    body[1..5].copy_from_slice(&model);
    body[6..9].copy_from_slice(&firmware);
    body[10] = 0xff;
    pkt(&body)
}

fn heartbeat(firmware: [u8; 3]) -> Packet {
    heartbeat_from(firmware, *b"m14a")
}

fn active_host(profile: Profile, firmware: [u8; 3]) -> Host {
    let mut host = Host::new();
    for _ in 0..MIN_STABLE_HEARTBEATS {
        assert_eq!(host.handle(&heartbeat(firmware)), None);
    }
    host.activate(profile).expect("the host has seen enough heartbeats");
    host
}

#[test]
fn factory_profile_matches_the_reference() {
    let fx = fixtures();
    let p = factory();
    assert_eq!(p.raw().len(), PROFILE_SIZE);
    assert_eq!(fx["size"].as_u64(), Some(PROFILE_SIZE as u64));
    assert_eq!(p.crcs().to_vec(), u32s(&fx["crcs"]));
    for layer in 0..LAYERS {
        assert_eq!(p.name(layer).unwrap(), fx["names"][layer].as_str().unwrap());
        assert_eq!(to_hex(&p.lighting(layer).unwrap()), fx["lighting"][layer].as_str().unwrap());
    }
    assert_eq!(to_hex(&p.globals()), fx["globals"].as_str().unwrap());
    for (place, record) in fx["records"].as_object().unwrap() {
        let (layer, key) = place.split_once(':').unwrap();
        let actual = p.record(layer.parse().unwrap(), key.parse().unwrap()).unwrap();
        assert_eq!(to_hex(&actual), record.as_str().unwrap(), "record {place}");
    }
}

#[test]
fn record_fields_match_the_reference() {
    let fx = fixtures();
    let p = factory();
    let fields = [
        ("travel", Field::Travel),
        ("init", Field::Init),
        ("press", Field::Press),
        ("release", Field::Release),
        ("mode", Field::Mode),
        ("count", Field::Count),
        ("time", Field::Time),
    ];
    for (name, field) in fields {
        assert_eq!(u64::from(p.get(0, 47, field).unwrap()), fx["fields_0_47"][name].as_u64().unwrap(), "{name}");
    }
    assert_eq!(p.actuation(0, 47).unwrap(), Actuation { init: 0, press: 200, release: 200 });
    let [action, action2] = p.actions(0, 47).unwrap();
    assert_eq!(to_hex(&action), fx["fields_0_47"]["action"].as_str().unwrap());
    assert_eq!(to_hex(&action2), fx["fields_0_47"]["action2"].as_str().unwrap());
    assert!(p.actions(0, 110).is_err());
}

#[test]
fn edits_match_the_reference() {
    let fx = fixtures();
    let original = factory();
    let mut p = original.clone();
    p.set_actuation(1, 32, Actuation { init: 5, press: 15, release: 12 }).unwrap();
    p.set_name(3, "Игры ⌨").unwrap();
    p.set_lighting(2, [0x93, 10, 200, 128, 60]).unwrap();
    assert_eq!(p.crcs().to_vec(), u32s(&fx["edited_crcs"]));
    assert_eq!(p.name(3).unwrap(), fx["edited_name3"].as_str().unwrap());
    assert_eq!(to_hex(&Sha256::digest(p.raw())), fx["edited_raw_sha"].as_str().unwrap());
    assert_eq!(original.crcs().to_vec(), u32s(&fx["crcs"]), "the original is untouched");
}

#[test]
fn hmc_round_trips() {
    let mut p = factory();
    p.set(0, 0, Field::Press, 42).unwrap();
    assert_eq!(Profile::from_hmc(&p.to_hmc()).unwrap(), p);
}

#[test]
fn long_names_are_cut_between_characters() {
    let mut p = factory();
    p.set_name(0, &"я".repeat(40)).unwrap(); // 80 bytes of UTF-8, the field holds 60
    assert_eq!(p.name(0).unwrap(), "я".repeat(30));
}

#[test]
fn bad_profiles_and_indexes_are_rejected() {
    assert_eq!(Profile::from_hmc(&[0; 2]), Err(ProfileError::TooShort));
    assert_eq!(Profile::from_hmc(&[0; 100]), Err(ProfileError::NotCompressed));
    // A valid zlib stream of the wrong size.
    let mut other = factory().to_hmc();
    other[3] ^= 1;
    assert_eq!(Profile::from_hmc(&other), Err(ProfileError::WrongFormat));

    let mut p = factory();
    assert_eq!(p.set(0, 0, Field::Init, 256), Err(ProfileError::ValueOutOfRange { field: Field::Init, value: 256 }));
    assert_eq!(p.record(6, 0), Err(ProfileError::NoSuchRecord { layer: 6, key: 0 }));
    assert_eq!(p.record(0, 110), Err(ProfileError::NoSuchRecord { layer: 0, key: 110 }));
    assert_eq!(p.name(6), Err(ProfileError::NoSuchLayer(6)));
}

#[test]
fn actuation_limits_match_the_reference() {
    let check = |init, press, release| Actuation { init, press, release }.check(330);
    assert_eq!(check(0, 200, 200), Ok(()));
    assert_eq!(check(10, 2, 4), Ok(()));
    assert_eq!(check(0, 5, 5), Err(ActuationProblem::TooShallow));
    assert_eq!(check(0, 200, 0), Err(ActuationProblem::TooShallow));
    assert_eq!(check(200, 200, 10), Err(ActuationProblem::TriggerBeyondTravel { depth: 400, travel: 330 }));
    assert_eq!(check(0, 100, 400), Err(ActuationProblem::ResetBeyondTravel { release: 400, travel: 330 }));
}

#[test]
fn reader_frames_packets_across_chunk_boundaries() {
    let fx = fixtures();
    let (a, b) = (packet(&fx, "heartbeat"), packet(&fx, "pull"));
    let stream = [a, b, a].concat();
    let mut reader = PacketReader::new();
    let mut out = reader.push(&stream[..7]);
    out.extend(reader.push(&stream[7..50]));
    out.extend(reader.push(&stream[50..]));
    assert_eq!(out, [a, b, a]);
    assert_eq!(reader.desyncs(), 0);
}

#[test]
fn reader_realigns_after_joining_mid_packet() {
    let fx = fixtures();
    let (a, b) = (packet(&fx, "heartbeat"), packet(&fx, "pull"));
    let stream = [&a[13..], &b[..], &a[..]].concat();
    let mut reader = PacketReader::new();
    let out = reader.push(&stream);
    assert_eq!(out[out.len() - 2..], [b, a]);
    assert!(reader.desyncs() > 0);
}

#[test]
fn host_answers_like_the_reference() {
    let fx = fixtures();
    let mut host = active_host(factory(), [2, 5, 7]);
    assert_eq!(host.handle(&packet(&fx, "heartbeat")), Some(packet(&fx, "hello_reply")));
    let rt = &fx["realtime"];
    let um = |v: &Value| i16::try_from(v.as_i64().unwrap()).unwrap();
    assert_eq!(
        host.realtime(),
        Some(Realtime {
            key: u8::try_from(rt[0].as_u64().unwrap()).unwrap(),
            triggered: rt[1].as_bool().unwrap(),
            depth_um: um(&rt[2]),
            deepest_um: um(&rt[3]),
            release_at_um: um(&fx["release_at"]),
        })
    );
    assert_eq!(host.handle(&packet(&fx, "pull")), Some(packet(&fx, "pull_reply")));
    assert_eq!(host.pulled(), 1);
}

#[test]
fn host_builds_setting_packets_like_the_reference() {
    let fx = fixtures();
    let p = factory();
    let mut host = active_host(p.clone(), [2, 5, 7]);
    assert!(!host.ready());
    assert_eq!(host.lighting_packets(), None);
    assert_eq!(host.globals_packet(), None);
    for layer in 0..LAYERS {
        let mut body = vec![cmd::LIGHTING, u8::try_from(layer).unwrap()];
        body.extend(p.lighting(layer).unwrap());
        assert_eq!(host.handle(&pkt(&body)), None);
    }
    let mut body = vec![cmd::GLOBALS];
    body.extend(p.globals());
    assert_eq!(host.handle(&pkt(&body)), None);
    assert!(host.ready());
    let lighting: Vec<String> = host.lighting_packets().unwrap().iter().map(|p| to_hex(p)).collect();
    let expected: Vec<&str> = fx["lighting_packets"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(lighting, expected);
    assert_eq!(to_hex(&host.globals_packet().unwrap()), fx["globals_packet"].as_str().unwrap());
}

#[test]
fn setting_packets_only_exist_while_active() {
    let p = factory();
    let push_state = |host: &mut Host| {
        for layer in 0..LAYERS {
            let mut body = vec![cmd::LIGHTING, u8::try_from(layer).unwrap()];
            body.extend(p.lighting(layer).unwrap());
            host.handle(&pkt(&body));
        }
        let mut body = vec![cmd::GLOBALS];
        body.extend(p.globals());
        host.handle(&pkt(&body));
        assert!(host.ready());
    };

    let mut listening = Host::new();
    push_state(&mut listening);
    assert_eq!((listening.lighting_packets(), listening.globals_packet()), (None, None), "listen mode");

    for stop in [pkt(&[cmd::FIRMWARE_REQUEST]), heartbeat([2, 5, 9])] {
        let mut host = active_host(p.clone(), [2, 5, 7]);
        push_state(&mut host);
        assert!(host.lighting_packets().is_some() && host.globals_packet().is_some());
        host.handle(&stop);
        assert!(host.halt().is_some());
        assert_eq!((host.lighting_packets(), host.globals_packet()), (None, None), "after a halt");
    }

    let mut host = active_host(p.clone(), [2, 5, 7]);
    push_state(&mut host);
    host.deactivate();
    assert_eq!((host.lighting_packets(), host.globals_packet()), (None, None), "after deactivating");
}

#[test]
fn host_never_replies_in_listen_mode() {
    let fx = fixtures();
    let mut host = Host::new();
    let packets = [
        packet(&fx, "heartbeat"),
        packet(&fx, "pull"),
        pkt(&[cmd::PULL_RECORD, 0, 0]),
        pkt(&[cmd::LIGHTING, 0, 1, 2, 3, 4, 5]),
    ];
    for _ in 0..5 {
        for p in &packets {
            assert_eq!(host.handle(p), None);
        }
    }
    assert_eq!(host.identity().unwrap().firmware, FirmwareVersion([2, 5, 7]));
    assert_eq!(host.mode(), Mode::Listen);
    assert_eq!(host.pulled(), 0);
}

#[test]
fn host_echoes_whatever_version_the_keyboard_reports() {
    for firmware in [[2, 5, 3], [2, 5, 9], [9, 9, 9]] {
        let mut host = active_host(factory(), firmware);
        let reply = host.handle(&heartbeat(firmware)).expect("an active host answers a heartbeat");
        assert_eq!(reply[1..4], firmware);
    }
}

#[test]
fn host_refuses_to_activate_too_early_or_for_another_model() {
    let mut host = Host::new();
    assert_eq!(host.activate(factory()), Err(ActivationBlocker::NoHeartbeat));
    host.handle(&heartbeat([2, 5, 7]));
    host.handle(&heartbeat([2, 5, 9])); // the version flips: the count starts over
    host.handle(&heartbeat([2, 5, 9]));
    assert_eq!(host.activate(factory()), Err(ActivationBlocker::Unstable));
    host.handle(&heartbeat([2, 5, 9]));
    assert_eq!(host.activate(factory()), Ok(()));

    let mut other = Host::new();
    for _ in 0..5 {
        other.handle(&heartbeat_from([2, 5, 7], *b"m66a"));
    }
    assert_eq!(other.activate(factory()), Err(ActivationBlocker::WrongModel(*b"m66a")));
}

#[test]
fn host_never_answers_a_firmware_request_and_stays_silent() {
    let fx = fixtures();
    for request in [pkt(&[cmd::FIRMWARE_REQUEST, b'm', b'1', b'4', b'a']), pkt(&[cmd::FIRMWARE_CHUNK, 0, 0, 0, 0, 25])]
    {
        let mut host = active_host(factory(), [2, 5, 7]);
        assert_eq!(host.handle(&request), None);
        assert_eq!(host.halt(), Some(HaltReason::FirmwareRequest));
        assert_eq!(host.mode(), Mode::Listen);
        assert_eq!(host.handle(&heartbeat([2, 5, 7])), None);
        assert_eq!(host.handle(&packet(&fx, "pull")), None);
        assert_eq!(host.activate(factory()), Err(ActivationBlocker::Halted(HaltReason::FirmwareRequest)));
        assert_eq!(host.firmware_requests(), 1);
    }
}

#[test]
fn host_stops_for_good_if_the_identity_changes_while_active() {
    let mut host = active_host(factory(), [2, 5, 7]);
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), None);
    assert_eq!(host.halt(), Some(HaltReason::IdentityChanged));
    assert_eq!(host.handle(&heartbeat([2, 5, 7])), None);
    assert!(!host.set_profile(factory()));

    let mut host = active_host(factory(), [2, 5, 7]);
    assert_eq!(host.handle(&heartbeat_from([2, 5, 7], *b"m66a")), None);
    assert_eq!(host.halt(), Some(HaltReason::IdentityChanged));
}

#[test]
fn host_ignores_record_pulls_outside_the_table() {
    let mut host = active_host(factory(), [2, 5, 7]);
    assert_eq!(host.handle(&pkt(&[cmd::PULL_RECORD, 6, 0])), None);
    assert_eq!(host.handle(&pkt(&[cmd::PULL_RECORD, 0, 110])), None);
    assert_eq!(host.handle(&pkt(&[cmd::PULL_RECORD, 255, 255])), None);
    assert_eq!(host.pulled(), 0);
}

#[test]
fn host_picks_up_profile_edits_in_the_next_hello() {
    let mut host = active_host(factory(), [2, 5, 7]);
    let before = host.handle(&heartbeat([2, 5, 7])).unwrap();
    let mut edited = factory();
    edited.set(0, 47, Field::Press, 20).unwrap();
    assert!(host.set_profile(edited));
    let after = host.handle(&heartbeat([2, 5, 7])).unwrap();
    assert_ne!(after[4..8], before[4..8], "the CRC of layer 0 changed");
    assert_eq!(after[8..28], before[8..28], "the others did not");
}

#[test]
fn deactivating_stops_replies_without_halting() {
    let mut host = active_host(factory(), [2, 5, 7]);
    host.deactivate();
    assert_eq!(host.handle(&heartbeat([2, 5, 7])), None);
    assert_eq!(host.halt(), None);
    assert_eq!(host.activate(factory()), Ok(()));
    assert!(host.handle(&heartbeat([2, 5, 7])).is_some());
}

#[test]
fn firmware_versions_are_classified() {
    assert!(FirmwareVersion([2, 5, 9]).is_known());
    assert!(!FirmwareVersion([2, 5, 8]).is_known());
    assert!(FirmwareVersion([2, 5, 8]).is_broken());
    assert_eq!(FirmwareVersion([2, 5, 9]).to_string(), "2.5.9");
}
