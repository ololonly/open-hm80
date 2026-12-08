//! Cross-checks against vectors produced by the Python reference implementation
//! (`scripts/gen_fixtures.py`, shared with the TypeScript suite), plus the safety rules of the host.

use hm80_core::{
    cmd, pkt, Action, ActionGroup, ActivationBlocker, Actuation, ActuationProblem, BindingProblem, CalibrationCommand,
    Field, FirmwareVersion, HaltReason, Host, KeyBinding, KeyMode, Mode, Packet, PacketReader, Profile, ProfileError,
    Realtime, CATALOG, COUNT_RANGE, LAYERS, MIN_STABLE_HEARTBEATS, MODES, NKEYS, PROFILE_SIZE, TIME_RANGE,
};
use hm80_core::{
    screen_file, ScreenCommand, ScreenFile, ScreenProblem, ScreenUploadState, SCREEN_HEIGHT, SCREEN_MAX_FRAMES,
    SCREEN_WIDTH,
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

fn action(hex: &Value) -> Action {
    Action(from_hex(hex.as_str().expect("fixture is a string")).try_into().expect("an action is 3 bytes"))
}

fn num(value: &Value) -> u16 {
    u16::try_from(value.as_u64().expect("fixture is a number")).expect("fixture fits 16 bits")
}

fn usize_of(value: &Value) -> usize {
    usize::try_from(value.as_u64().expect("fixture is a number")).expect("fixture fits usize")
}

/// A factory profile with some record bytes replaced, built the way the official app stores it.
fn profile_with(patches: &[(usize, usize, usize, &[u8])]) -> Profile {
    use std::io::Write;
    let mut raw = factory().raw().to_vec();
    for &(layer, key, offset, bytes) in patches {
        let o = 0x13b0 + (layer * 110 + key) * 18 + offset;
        raw[o..o + bytes.len()].copy_from_slice(bytes);
    }
    let mut encoder = flate2::write::ZlibEncoder::new(
        u32::try_from(PROFILE_SIZE).unwrap().to_be_bytes().to_vec(),
        flate2::Compression::default(),
    );
    encoder.write_all(&raw).unwrap();
    let profile = Profile::from_hmc(&encoder.finish().unwrap()).unwrap();
    assert_eq!(profile.raw(), raw);
    profile
}

#[test]
fn bindings_read_like_the_reference() {
    let fx = fixtures();
    let p = factory();
    let fields = &fx["fields_0_47"];
    let b = p.binding(0, 47).unwrap();
    assert_eq!(u16::from(u8::from(b.mode)), num(&fields["mode"]));
    assert_eq!((b.action, b.action2), (action(&fields["action"]), action(&fields["action2"])));
    assert_eq!((b.count, b.time, b.jitter), (num(&fields["count"]), num(&fields["time"]), false));
    for layer in 0..LAYERS {
        for key in 0..NKEYS {
            assert_eq!(p.binding(layer, key).unwrap().action, action(&fx["factory_actions"][layer][key]));
        }
    }
    assert_eq!(p.binding(0, 110), Err(ProfileError::NoSuchRecord { layer: 0, key: 110 }));
}

#[test]
fn known_actions_are_the_ones_the_reference_offers() {
    let fx = fixtures();
    let mut offered: Vec<Action> =
        fx["factory_actions"].as_array().unwrap().iter().flat_map(|l| l.as_array().unwrap()).map(action).collect();
    offered.extend(fx["media_keys"].as_array().unwrap().iter().map(|m| action(&m[0])));
    for group in fx["function_groups"].as_array().unwrap() {
        let kind = u8::try_from(group[0].as_u64().unwrap()).unwrap();
        offered.extend(
            group[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| Action([kind, u8::try_from(c.as_u64().unwrap()).unwrap(), 0xff])),
        );
    }
    for kind in 0..=u8::MAX {
        for code in 0..=u8::MAX {
            let a = Action([kind, code, 0xff]);
            assert_eq!(a.is_known(), offered.contains(&a), "{a:?}");
            if a.is_known() && code != 0xff {
                assert!(
                    fx["actions"][kind.to_string()][code.to_string()].is_string(),
                    "{a:?} is named by the reference"
                );
            }
        }
    }
    assert!(action(&fx["no_action"]).is_known() && Action::NONE == action(&fx["no_action"]));
    assert!(Action::FN.is_known());
    assert!(!Action([0, 4, 0]).is_known(), "extra must be 0xFF");
    assert!(!Action([6, 0, 0xff]).is_known() && !Action([5, 0, 0xff]).is_known() && !Action([1, 1, 0xff]).is_known());
}

#[test]
fn key_modes_match_the_reference() {
    let fx = fixtures();
    let modes = &fx["key_modes"];
    let range = |name: &str| (num(&fx[name][0]), num(&fx[name][1]));
    let ((count_min, count_max), (time_min, time_max)) = (range("count_range"), range("time_range"));
    assert_eq!(num(&fx["jitter"]), 0x8000);
    let parsed: Vec<u64> = fx["parse_layer_modes"].as_array().unwrap().iter().map(|m| m.as_u64().unwrap()).collect();
    for m in 0..=u8::MAX {
        let mode = KeyMode::from(m);
        assert_eq!(u8::from(mode), m);
        let spec = &modes[m.to_string()];
        let plain = KeyBinding {
            mode,
            action: Action([0, 4, 0xff]),
            action2: Action::NONE,
            count: count_min,
            time: time_min,
            jitter: false,
        };
        if spec.is_null() {
            assert_eq!(plain.check(), Err(BindingProblem::ModeNotSettable(mode)), "mode {m}");
            continue;
        }
        assert!(parsed.contains(&u64::from(m)), "the reference's layer files accept mode {m}");
        let [second, count, time, jitter] =
            [&spec[1], &spec[2], &spec[3], &spec[4]].map(|v| !v.is_null() && v != false);
        let ok = KeyBinding { action2: if second { Action([0, 5, 0xff]) } else { Action::NONE }, ..plain };
        assert_eq!(ok.check(), Ok(()), "mode {m}");
        assert_eq!(KeyBinding { count: count_max, time: time_max, ..ok }.check(), Ok(()), "mode {m}");
        let swapped = KeyBinding { action2: if second { Action::NONE } else { Action([0, 5, 0xff]) }, ..ok };
        assert_eq!(
            swapped.check(),
            Err(if second {
                BindingProblem::MissingAction
            } else {
                BindingProblem::UnusedSecondAction(Action([0, 5, 0xff]))
            }),
            "mode {m}"
        );
        for bad in [count_min - 1, count_max + 1] {
            let expected = if count { Err(BindingProblem::CountOutOfRange(bad)) } else { Ok(()) };
            assert_eq!(KeyBinding { count: bad, ..ok }.check(), expected, "mode {m}");
        }
        for bad in [time_min - 1, time_max + 1] {
            let expected = if time { Err(BindingProblem::TimeOutOfRange(bad)) } else { Ok(()) };
            assert_eq!(KeyBinding { time: bad, ..ok }.check(), expected, "mode {m}");
        }
        let expected = if jitter { Ok(()) } else { Err(BindingProblem::JitterUnsupported) };
        assert_eq!(KeyBinding { jitter: true, ..ok }.check(), expected, "mode {m}");
    }
    assert!(!parsed.contains(&7), "the reference rejects mode 7 in a layer file");
    assert_eq!((COUNT_RANGE, TIME_RANGE), (count_min..=count_max, time_min..=time_max));
    let label = |v: &Value| v.as_str().map(str::to_owned);
    for spec in MODES {
        let m = &modes[u8::from(spec.mode).to_string()];
        let own = [Some(spec.action), spec.action2, spec.count, spec.time].map(|l| l.map(str::to_owned));
        assert_eq!(own, [&m[0], &m[1], &m[2], &m[3]].map(label), "{}", spec.name);
        assert_eq!(spec.jitter, m[4] == true, "{}", spec.name);
        assert_eq!(spec.mode.spec(), Some(&spec));
    }
    assert_eq!(MODES.len(), modes.as_object().unwrap().len(), "every settable mode is listed");
    assert_eq!((KeyMode::Cover.tag(), KeyMode::Unknown(9).tag(), KeyMode::Press.tag()), ("SOCD", "?", ""));
    assert_eq!(KeyMode::Unknown(9).name(), "Unknown mode 9");
    assert_eq!(KeyMode::RapidFire.name(), "Rapid fire");
}

#[test]
fn binding_edits_match_the_reference() {
    let fx = fixtures();
    let original = factory();
    let mut p = original.clone();
    let edits = fx["binding_edits"].as_array().unwrap();
    for edit in edits {
        let (layer, key, fields) = (usize_of(&edit[0]), usize_of(&edit[1]), &edit[2]);
        let mut b = p.binding(layer, key).unwrap();
        b.mode = KeyMode::from(u8::try_from(fields["mode"].as_u64().unwrap()).unwrap());
        b.action = action(&fields["action"]);
        b.action2 = action(&fields["action2"]);
        if !fields["count"].is_null() {
            b.count = num(&fields["count"]);
        }
        if !fields["time"].is_null() {
            let time = num(&fields["time"]);
            (b.time, b.jitter) = (time & 0x7fff, time & 0x8000 != 0);
        }
        p.set_binding(layer, key, b).unwrap();
        assert_eq!(p.binding(layer, key), Ok(b));
    }
    assert_eq!(p.crcs().to_vec(), u32s(&fx["binding_crcs"]));
    assert_eq!(to_hex(&Sha256::digest(p.raw())), fx["binding_raw_sha"].as_str().unwrap());
    assert_eq!(original.crcs().to_vec(), u32s(&fx["crcs"]), "the original is untouched");
    let mut host = active_host(p, [2, 5, 7]);
    for (edit, reply) in edits.iter().zip(fx["binding_pull_replies"].as_array().unwrap()) {
        let pull = pkt(&[
            cmd::PULL_RECORD,
            u8::try_from(usize_of(&edit[0])).unwrap(),
            u8::try_from(usize_of(&edit[1])).unwrap(),
        ]);
        assert_eq!(host.handle(&pull).map(|r| to_hex(&r)).as_deref(), reply.as_str());
    }
}

#[test]
fn unknown_stored_values_are_read_and_kept_as_they_are() {
    let p = profile_with(&[
        (0, 5, 7, &[5, 6, 1, 2, 5, 0, 0xff, 0xff, 0xff, 0xff, 0xff]),
        (1, 6, 7, &[7, 9, 9, 9, 1, 0x11, 0x22, 0, 0, 0x34, 0x12]),
        (2, 83, 7, &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x80, 0, 0, 0x80]),
    ]);
    let before = p.raw().to_vec();
    let stored = |b: KeyBinding| {
        let mut bytes = vec![u8::from(b.mode)];
        bytes.extend(b.action.0);
        bytes.extend(b.action2.0);
        bytes.extend(b.count.to_le_bytes());
        bytes.extend((b.time | if b.jitter { 0x8000 } else { 0 }).to_le_bytes());
        bytes
    };
    for (layer, key) in [(0, 5), (1, 6), (2, 83)] {
        let b = p.binding(layer, key).unwrap();
        assert_eq!(stored(b), p.record(layer, key).unwrap()[7..], "{layer}:{key}");
        assert!(b.check().is_err(), "{layer}:{key}");
        let mut copy = p.clone();
        assert!(matches!(copy.set_binding(layer, key, b), Err(ProfileError::Binding(_))));
        assert_eq!(copy, p, "a refused binding changes nothing");
    }
    assert_eq!(p.binding(0, 5).unwrap().mode, KeyMode::Cover);
    assert_eq!(p.binding(1, 6).unwrap().mode, KeyMode::Unknown(7));
    assert_eq!(p.binding(2, 83).unwrap().mode, KeyMode::Unknown(0xff));
    assert_eq!(p.raw(), before, "reading changes nothing");
    assert_eq!(Profile::from_hmc(&p.to_hmc()).unwrap().raw(), before);
}

#[test]
fn bindings_are_validated_before_they_are_written() {
    let plain = KeyBinding {
        mode: KeyMode::Press,
        action: Action::NONE,
        action2: Action::NONE,
        count: 10,
        time: 10,
        jitter: false,
    };
    assert_eq!(plain.check(), Ok(()), "a key that does nothing");
    assert_eq!(KeyBinding { action: Action::FN, ..plain }.check(), Ok(()));
    for bad in
        [Action([6, 0, 0xff]), Action([5, 1, 0xff]), Action([1, 1, 0xff]), Action([3, 13, 0xff]), Action([0, 4, 0])]
    {
        assert_eq!(KeyBinding { action: bad, ..plain }.check(), Err(BindingProblem::UnknownAction(bad)));
        assert_eq!(KeyBinding { action2: bad, ..plain }.check(), Err(BindingProblem::UnknownAction(bad)));
    }
    let rapid = KeyBinding { mode: KeyMode::RapidFire, action: Action([0, 4, 0xff]), time: 50, ..plain };
    assert_eq!(rapid.check(), Ok(()));
    assert_eq!(KeyBinding { action: Action::NONE, ..rapid }.check(), Err(BindingProblem::MissingAction));
    assert_eq!(KeyBinding { action: Action::FN, ..rapid }.check(), Err(BindingProblem::LayerFunctionWithMode));
    assert_eq!(
        KeyBinding { action: Action([4, 2, 0xff]), ..rapid }.check(),
        Err(BindingProblem::LayerFunctionWithMode)
    );
    let tap_hold = KeyBinding { mode: KeyMode::ShortLong, action2: Action([4, 0x16, 0xff]), ..rapid };
    assert_eq!(tap_hold.check(), Err(BindingProblem::LayerFunctionWithMode));
    assert_eq!(KeyBinding { time: 0x8000, ..plain }.check(), Err(BindingProblem::TimeOutOfRange(0x8000)));
    assert_eq!(
        KeyBinding { mode: KeyMode::Cover, ..plain }.check(),
        Err(BindingProblem::ModeNotSettable(KeyMode::Cover))
    );

    let mut p = factory();
    let leftover = p.binding(0, 47).unwrap();
    assert_eq!(leftover.check(), Err(BindingProblem::UnusedSecondAction(Action([0, 7, 0xff]))), "factory A on layer 0");
    assert_eq!(
        p.set_binding(0, 3, KeyBinding { action: Action::FN, ..rapid }),
        Err(ProfileError::Binding(BindingProblem::LayerFunctionWithMode))
    );
    assert_eq!(p, factory());
    assert_eq!(p.set_binding(6, 0, plain), Err(ProfileError::NoSuchRecord { layer: 6, key: 0 }));
}

#[test]
fn fn_reachability_follows_the_keys_bound_to_fn() {
    let mut p = factory();
    assert_eq!(p.fn_reachable(), [true; 5]);
    let fn_key = p.binding(2, 79).unwrap();
    p.set_binding(2, 79, KeyBinding { action: Action([0, 0x2c, 0xff]), ..fn_key }).unwrap();
    assert_eq!(p.fn_reachable(), [true, true, false, true, true]);
    p.set_binding(2, 0, KeyBinding { action: Action::FN, ..fn_key }).unwrap();
    assert_eq!(p.fn_reachable(), [true; 5]);
    p.set(3, 79, Field::Mode, 1).unwrap(); // only a raw write can put a mode on the Fn key
    assert_eq!(p.fn_reachable(), [true, true, true, false, true]);
    let mut fn_layer_only = factory();
    fn_layer_only.set_binding(5, 0, KeyBinding { action: Action::FN, ..fn_key }).unwrap();
    assert_eq!(fn_layer_only.fn_reachable(), [true; 5], "the Fn layer is not counted");
}

#[test]
fn factory_bindings_match_the_factory_profile() {
    let p = factory();
    for layer in 0..LAYERS {
        for key in 0..NKEYS {
            let default = KeyBinding::factory(layer, key).unwrap();
            let mut stored = p.binding(layer, key).unwrap();
            if layer < 2 && (key == 47 || key == 49) {
                assert_ne!(stored.action2, Action::NONE, "the A/D leftover is still in the factory profile");
                stored.action2 = Action::NONE;
            }
            assert_eq!(default, stored, "{layer}:{key}");
            assert_eq!(default.check(), Ok(()), "{layer}:{key}");
        }
    }
    assert_eq!(KeyBinding::factory(6, 0), Err(ProfileError::NoSuchRecord { layer: 6, key: 0 }));
    assert_eq!(KeyBinding::factory(0, NKEYS), Err(ProfileError::NoSuchRecord { layer: 0, key: NKEYS }));
}

#[test]
fn the_catalog_offers_exactly_the_known_actions_with_the_references_names() {
    let fx = fixtures();
    let offered: Vec<(Action, &str)> = CATALOG.iter().flat_map(ActionGroup::actions).collect();
    for kind in 0..=u8::MAX {
        for code in 0..=u8::MAX {
            let a = Action([kind, code, 0xff]);
            let in_catalog = offered.iter().filter(|(o, _)| *o == a).count();
            // The Fn layer's own Fn key (04 FF) is only ever restored, never offered.
            let expected = usize::from(a.is_known() && a != Action([4, 0xff, 0xff]));
            assert_eq!(in_catalog, expected, "{a:?}");
        }
    }
    let mut p = factory();
    for &(a, name) in &offered {
        let reference = fx["actions"][a.0[0].to_string()][a.0[1].to_string()].as_str().unwrap_or("Nothing");
        let reference =
            if a.0[0] == 0 && (0x84..=0x87).contains(&a.0[1]) { format!("R {reference}") } else { reference.into() };
        assert_eq!(name, reference, "{a:?}");
        assert_eq!(a.label(), name);
        let plain = KeyBinding { action: a, ..KeyBinding::factory(3, 0).unwrap() };
        p.set_binding(3, 0, plain).unwrap();
        assert_eq!(p.binding(3, 0).unwrap().action, a);
    }
    let names: std::collections::HashSet<_> = offered.iter().map(|(_, name)| name).collect();
    assert_eq!(names.len(), offered.len(), "every name is unique");
    assert_eq!(Action([4, 0xff, 0xff]).label(), "Nothing");
    assert_eq!(Action([3, 13, 0xff]).label(), "03 0D FF", "unknown actions are shown as bytes");
    assert_eq!(Action([0, 4, 0]).label(), "00 04 00");
}

#[test]
fn socd_pairs_are_validated_against_the_profile() {
    use hm80_core::{GlobalEdit, GlobalsProblem, SOCD_LAYERS};
    const A: usize = 47;
    const D: usize = 49;
    const W: usize = 32;
    fn refused<T>(problem: GlobalsProblem) -> Result<T, ProfileError> {
        Err(ProfileError::Globals(problem))
    }
    let mut p = factory();
    assert_eq!(p.socd_pair(0, 0), Ok(None), "the factory has no pairs");
    assert_eq!(p.socd_pair(SOCD_LAYERS, 0), refused(GlobalsProblem::NoSuchLayer(SOCD_LAYERS)));

    p.set_socd_pair(1, 0, Some([A, D])).expect("valid");
    assert_eq!(p.socd_pair(1, 0), Ok(Some([A, D])));
    assert_eq!(p.globals()[13..15], [47, 49], "9 + 1*4 + 0*2");
    assert_eq!(p.set_socd_pair(1, 1, Some([W, D])), refused(GlobalsProblem::InOtherPair(D)));
    p.set_socd_pair(0, 1, Some([W, D])).expect("pairs of other layers do not matter");
    p.set_socd_pair(1, 0, Some([D, W])).expect("a pair is replaced, not checked against itself");
    assert_eq!(p.set_socd_pair(1, 0, Some([A, A])), refused(GlobalsProblem::SameKey));
    assert_eq!(p.set_socd_pair(1, 0, Some([A, NKEYS])), refused(GlobalsProblem::NoSuchKey(NKEYS)));

    p.set(0, W, Field::Travel, 400).expect("a key");
    assert_eq!(p.set_socd_pair(2, 0, Some([A, W])), refused(GlobalsProblem::TravelDiffers));
    p.set(3, A, Field::Travel, 400).expect("a key");
    assert_eq!(p.set_socd_pair(2, 0, Some([A, W])), refused(GlobalsProblem::TravelDiffers), "layer 0 counts");

    let before = p.globals();
    p.set_socd_pair(1, 0, None).expect("clearing");
    assert_eq!(p.socd_pair(1, 0), Ok(None));
    assert_eq!(p.globals()[13..15], [0xff, 0xff]);
    assert_eq!((&p.globals()[..13], &p.globals()[15..]), (&before[..13], &before[15..]), "nothing else changes");
    assert_eq!(p.edit_globals(GlobalEdit::ActiveLayer(5)), refused(GlobalsProblem::NoSuchLayer(5)));
}

/// A `0x19` packet from the keyboard: `[0x19]` then six-byte entries `[key][status][rest u16 le][bottom u16 le]`.
fn calibration_packet(entries: &[[u8; 6]]) -> Packet {
    let mut body = vec![cmd::CALIBRATION];
    body.extend(entries.concat());
    pkt(&body)
}

#[test]
fn calibration_table_is_read_five_keys_a_packet() {
    let mut host = Host::new();
    assert!(host.calibration().is_empty(), "nothing is reported until the keyboard sends it");
    // Reference `protocol.py:408-414`: entries are (key, status, rest u16, bottom u16), five to a packet.
    let reply = host.handle(&calibration_packet(&[
        [0, 2, 0x34, 0x12, 0x78, 0x56],
        [1, 1, 10, 0, 20, 0],
        [2, 0, 0, 0, 0, 0],
        [83, 2, 1, 0, 2, 0],
        [40, 2, 0xff, 0xff, 0xfe, 0xff],
    ]));
    assert_eq!(reply, None, "the table is only read, never answered");
    let table = host.calibration();
    assert_eq!(table.len(), 5);
    assert_eq!(table[&0], hm80_core::CalibrationEntry { status: 2, rest: 0x1234, bottom: 0x5678 });
    assert_eq!(table[&1], hm80_core::CalibrationEntry { status: 1, rest: 10, bottom: 20 });
    assert_eq!(table[&2], hm80_core::CalibrationEntry { status: 0, rest: 0, bottom: 0 });
    assert_eq!(table[&83].status, 2);
    assert_eq!((table[&40].rest, table[&40].bottom), (0xffff, 0xfffe));
}

#[test]
fn calibration_single_key_form_and_later_reports_replace() {
    let mut host = Host::new();
    // Byte 7 is 0xFE: only the first entry (bytes 1-6) is a key.
    let mut single = vec![cmd::CALIBRATION, 7, 2, 100, 0, 200, 0, 0xfe, 9, 9, 9, 9, 9];
    single.resize(31, 0);
    host.handle(&pkt(&single));
    assert_eq!(host.calibration().len(), 1, "the bytes after the marker are not entries");
    assert_eq!(host.calibration()[&7], hm80_core::CalibrationEntry { status: 2, rest: 100, bottom: 200 });
    host.handle(&calibration_packet(&[[7, 1, 5, 0, 6, 0]]));
    assert_eq!(host.calibration()[&7].status, 1, "the newest report wins");
}

#[test]
fn calibration_entries_for_unknown_keys_are_ignored() {
    let mut host = Host::new();
    let beyond = u8::try_from(NKEYS).expect("fits");
    host.handle(&calibration_packet(&[
        [beyond, 2, 1, 0, 2, 0],
        [0xff, 2, 1, 0, 2, 0],
        [3, 2, 1, 0, 2, 0],
        [beyond + 1, 1, 1, 0, 2, 0],
        [200, 1, 1, 0, 2, 0],
    ]));
    assert_eq!(host.calibration().keys().copied().collect::<Vec<_>>(), vec![3]);
}

#[test]
fn calibration_packets_are_start_and_stop_only_and_only_while_active() {
    // Reference `gui.py:638`: `self.send([pkt(b'\x19\x01' if on else b'\x19\x00')])   # 19 00 also saves; 19 02
    // (factory) is never sent`. A body shorter than 31 bytes is zero-padded, then the checksum.
    let expected = |arg: u8| {
        let mut p = [0; 32];
        p[..2].copy_from_slice(&[0x19, arg]);
        p[31] = 0x19 + arg;
        p
    };
    let host = active_host(factory(), [2, 5, 9]);
    // The enum is the only way to ask for one, and it has exactly these two values: `19 02` cannot be built.
    let all = [CalibrationCommand::Start, CalibrationCommand::Stop].map(|command| match command {
        CalibrationCommand::Start | CalibrationCommand::Stop => host.calibration_packet(command),
    });
    assert_eq!(all, [Some(expected(1)), Some(expected(0))]);

    let listening = Host::new();
    for command in [CalibrationCommand::Start, CalibrationCommand::Stop] {
        assert_eq!(listening.calibration_packet(command), None, "listen mode");
    }
    for stop in [pkt(&[cmd::FIRMWARE_REQUEST]), heartbeat([2, 5, 8])] {
        let mut host = active_host(factory(), [2, 5, 9]);
        host.handle(&stop);
        assert!(host.halt().is_some());
        assert_eq!(host.calibration_packet(CalibrationCommand::Stop), None, "after a halt");
    }
    let mut host = active_host(factory(), [2, 5, 9]);
    host.deactivate();
    assert_eq!(host.calibration_packet(CalibrationCommand::Start), None, "after deactivating");
}

#[test]
fn the_hello_is_the_same_before_during_and_after_calibration() {
    let p = factory();
    let mut host = active_host(p.clone(), [2, 5, 9]);
    // The whole hello: 01, the keyboard's version, six CRC-32s, then 0 in byte 28 (no calibration page flag).
    let mut body = vec![cmd::HEARTBEAT, 2, 5, 9];
    body.extend(p.crcs().iter().flat_map(|crc| crc.to_le_bytes()));
    body.push(0);
    assert_eq!(body.len(), 29);
    let hello = pkt(&body);

    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "before");
    let _ = host.calibration_packet(CalibrationCommand::Start).expect("active");
    let mut single = vec![cmd::CALIBRATION, 7, 2, 100, 0, 200, 0, 0xfe];
    single.resize(31, 0);
    host.handle(&pkt(&single));
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "during");
    let _ = host.calibration_packet(CalibrationCommand::Stop).expect("active");
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "after");
}

#[test]
fn keys_measured_one_at_a_time_are_reported_once() {
    let mut host = Host::new();
    host.handle(&calibration_packet(&[[1, 2, 1, 0, 2, 0], [2, 2, 1, 0, 2, 0]]));
    assert!(host.take_just_calibrated().is_empty(), "the whole table is not a measurement");
    for key in [7, 9, 7] {
        let mut single = vec![cmd::CALIBRATION, key, 1, 100, 0, 200, 0, 0xfe];
        single.resize(31, 0);
        host.handle(&pkt(&single));
    }
    assert_eq!(host.take_just_calibrated().into_iter().collect::<Vec<_>>(), vec![7, 9]);
    assert!(host.take_just_calibrated().is_empty(), "taken");
}

fn screen_case(fx: &Value, i: usize) -> (String, u16, u16, bool, Vec<u8>, String) {
    let case = &fx["screen_files"][i];
    let size = |j: usize| u16::try_from(case[j].as_u64().expect("a size")).expect("small");
    (
        case[0].as_str().expect("a name").to_owned(),
        size(1),
        size(2),
        case[3].as_bool().expect("alpha"),
        from_hex(case[4].as_str().expect("rgba")),
        case[5].as_str().expect("file").to_owned(),
    )
}

#[test]
fn screen_files_match_the_reference() {
    // Header, name cut, checksum and padding from `protocol.py:287-292`; the RGBA to RGB565 step is hand-made in the
    // generator (the reference does it with Qt, `gui.py:125-134`).
    let fx = fixtures();
    let cases = fx["screen_files"].as_array().expect("cases").len();
    assert_eq!(cases, 6);
    for i in 0..cases {
        let (name, width, height, alpha, rgba, file) = screen_case(&fx, i);
        let built = screen_file(&name, width, height, 1, 0, alpha, &rgba).expect("valid");
        assert_eq!(to_hex(&built), file, "{name} {width}x{height} alpha {alpha}");
        assert_eq!(built.len() % 256, 0);
    }
    // The 19-byte cut counts bytes, so a UTF-8 name can be cut inside a character, like the reference.
    let (name, ..) = screen_case(&fx, 4);
    let file = from_hex(&screen_case(&fx, 4).5);
    assert_eq!(&file[4..23], &name.as_bytes()[..19]);
    assert_eq!(file[23], 0);
    // A full-screen PNG pads 41 + 240·135·3 bytes like `pad256`.
    let full =
        screen_file("user.png", SCREEN_WIDTH, SCREEN_HEIGHT, 1, 0, true, &vec![0; 240 * 135 * 4]).expect("valid");
    let padded = &fx["screen_pad256"].as_array().expect("pairs")[5];
    assert_eq!(padded[0].as_u64(), Some(41 + 240 * 135 * 3));
    assert_eq!(Some(full.len() as u64), padded[1].as_u64());
}

#[test]
fn screen_files_are_validated() {
    let ok = |w: u16, h: u16| vec![0; usize::from(w) * usize::from(h) * 4];
    assert_eq!(screen_file("a", 0, 1, 1, 0, false, &[]), Err(ScreenProblem::Width(0)));
    assert_eq!(screen_file("a", 241, 1, 1, 0, false, &ok(241, 1)), Err(ScreenProblem::Width(241)));
    assert_eq!(screen_file("a", 1, 0, 1, 0, false, &[]), Err(ScreenProblem::Height(0)));
    assert_eq!(screen_file("a", 1, 136, 1, 0, false, &ok(1, 136)), Err(ScreenProblem::Height(136)));
    assert_eq!(
        screen_file("a", 2, 2, 1, 0, false, &ok(2, 1)),
        Err(ScreenProblem::PixelBuffer { expected: 16, actual: 8 })
    );
    assert_eq!(screen_file("", 1, 1, 1, 0, false, &ok(1, 1)), Err(ScreenProblem::Name));
    assert_eq!(screen_file("a\0b", 1, 1, 1, 0, false, &ok(1, 1)), Err(ScreenProblem::Name));
    assert!(screen_file("a", 240, 135, 1, 0, true, &ok(240, 135)).is_ok());
}

#[test]
fn still_images_are_named_and_announced_like_the_reference() {
    // `gui.py:101-104, 120, 136-138`: `user.<ext>` with jpeg as jpg, alpha for PNG only, and
    // `announce = pad256(41 + w*h*frames*(3 if gif/png else 2))`. For one frame that is the file's own length.
    let rgba = vec![7; 3 * 5 * 4];
    for (ext, name, alpha, per_pixel) in [
        ("png", "user.png", true, 3u32),
        ("PNG", "user.png", true, 3),
        ("jpg", "user.jpg", false, 2),
        ("jpeg", "user.jpg", false, 2),
        ("bmp", "user.bmp", false, 2),
    ] {
        let file = ScreenFile::still(ext, 3, 5, alpha, &rgba).expect("supported");
        assert_eq!(file.bytes(), screen_file(name, 3, 5, 1, 0, alpha, &rgba).expect("valid"), "{ext}");
        let announce = (41 + 3 * 5 * per_pixel).div_ceil(256) * 256;
        assert_eq!(file.announce(), announce, "{ext}");
        assert_eq!(Ok(file.announce()), u32::try_from(file.bytes().len()), "{ext}");
    }
    assert_eq!(ScreenFile::still("gif", 3, 5, false, &rgba), Err(ScreenProblem::Animated));
    assert_eq!(ScreenFile::still("tiff", 3, 5, false, &rgba), Err(ScreenProblem::Format("tiff".into())));
    assert_eq!(ScreenFile::still("png", 3, 5, false, &rgba), Err(ScreenProblem::Alpha));
    assert_eq!(ScreenFile::still("bmp", 3, 5, true, &rgba), Err(ScreenProblem::Alpha));
    assert_eq!(
        ScreenFile::still("bmp", 3, 4, false, &rgba),
        Err(ScreenProblem::PixelBuffer { expected: 48, actual: 60 })
    );
}

/// The fixture's 2×2 PNG: 256 bytes after padding.
fn small_png(fx: &Value) -> ScreenFile {
    let (_, width, height, alpha, rgba, _) = screen_case(fx, 3);
    ScreenFile::still("png", width, height, alpha, &rgba).expect("valid")
}

fn screen_request(body: &[u8]) -> Packet {
    pkt(&[&[cmd::SCREEN], body].concat())
}

fn chunk_request(offset: u32, length: u8) -> Packet {
    let mut body = vec![0x03];
    body.extend(offset.to_le_bytes());
    body.push(length);
    screen_request(&body)
}

#[test]
fn a_screen_upload_matches_the_reference_exchange() {
    // Ready, then chunk requests (one asking for 30 bytes, clamped to 24; the last one short), then file done.
    let fx = fixtures();
    let mut host = active_host(factory(), [2, 5, 9]);
    assert_eq!(host.screen_upload(), None);
    let start = host.screen_packet(ScreenCommand::Start(small_png(&fx))).expect("active");
    assert_eq!(start, packet(&fx, "screen_start"));
    assert_eq!(host.screen_upload().map(|p| (p.state, p.sent, p.total)), Some((ScreenUploadState::Waiting, 0, 256)));
    let exchange = fx["screen_exchange"].as_array().expect("steps");
    assert_eq!(exchange.len(), 5);
    for step in exchange {
        let request: Packet = from_hex(step[0].as_str().expect("hex")).try_into().expect("one packet");
        let replies = step[1].as_array().expect("replies");
        assert_eq!(replies.len(), 1);
        let reply: Packet = from_hex(replies[0].as_str().expect("hex")).try_into().expect("one packet");
        assert_eq!(host.handle(&request), Some(reply), "reply to {}", step[0]);
    }
    let done = host.screen_upload().expect("kept");
    assert_eq!((done.state, done.sent, done.total, done.requests), (ScreenUploadState::Done, 256, 256, 3));
    assert!(!done.state.running());
    assert_eq!(host.handle(&chunk_request(0, 24)), None, "nothing after the end");
    assert_eq!(host.handle(&screen_request(&[0x05])), None);
}

#[test]
fn screen_packets_are_built_only_while_active_and_one_upload_at_a_time() {
    let fx = fixtures();
    let mut listening = Host::new();
    assert_eq!(listening.screen_packet(ScreenCommand::Start(small_png(&fx))), None, "listen mode");
    assert_eq!(listening.screen_packet(ScreenCommand::Cancel), None);
    assert_eq!(listening.handle(&screen_request(&[0x01])), None);

    let mut host = active_host(factory(), [2, 5, 9]);
    assert_eq!(host.handle(&screen_request(&[0x01])), None, "0x1D is ignored without an upload");
    assert_eq!(host.handle(&chunk_request(0, 24)), None);
    assert_eq!(host.screen_packet(ScreenCommand::Cancel), None, "nothing to cancel");
    assert!(host.screen_packet(ScreenCommand::Start(small_png(&fx))).is_some());
    assert_eq!(host.screen_packet(ScreenCommand::Start(small_png(&fx))), None, "one upload at a time");
    assert_eq!(host.screen_packet(ScreenCommand::Cancel), Some(packet(&fx, "screen_cancel")));
    assert_eq!(host.screen_upload().map(|p| p.state), Some(ScreenUploadState::Cancelled));
    assert_eq!(host.screen_packet(ScreenCommand::Cancel), None, "cancelled once");
    assert_eq!(host.handle(&screen_request(&[0x01])), None, "a cancelled upload answers nothing");
    assert!(host.screen_packet(ScreenCommand::Start(small_png(&fx))).is_some(), "a new upload after a cancel");

    host.deactivate();
    assert_eq!(host.screen_upload(), None, "deactivating ends the upload");
    assert_eq!(host.handle(&screen_request(&[0x01])), None);
    assert_eq!(host.screen_packet(ScreenCommand::Cancel), None);
}

#[test]
fn out_of_range_chunk_requests_end_the_upload_with_a_cancel() {
    let fx = fixtures();
    let cancel = packet(&fx, "screen_cancel");
    let header = |host: &mut Host| host.handle(&screen_request(&[0x01])).expect("the header");
    let cases: [(&str, bool, u32, u8); 5] = [
        ("past the end", true, 250, 16),
        ("clamped, still past the end", true, 240, 30),
        ("far past the end", true, u32::MAX, 24),
        ("empty", true, 0, 0),
        ("before the header", false, 0, 24),
    ];
    for (what, after_header, offset, length) in cases {
        let mut host = active_host(factory(), [2, 5, 9]);
        host.screen_packet(ScreenCommand::Start(small_png(&fx))).expect("active");
        if after_header {
            header(&mut host);
        }
        assert_eq!(host.handle(&chunk_request(offset, length)), Some(cancel), "{what}");
        let progress = host.screen_upload().expect("kept");
        assert_eq!(progress.state, ScreenUploadState::Failed { offset, length }, "{what}");
        assert_eq!(progress.sent, 0, "{what}: no data went out");
        assert_eq!(host.handle(&chunk_request(0, 24)), None, "{what}: nothing more is answered");
    }
    // The last full chunk inside the file is fine.
    let mut host = active_host(factory(), [2, 5, 9]);
    host.screen_packet(ScreenCommand::Start(small_png(&fx))).expect("active");
    header(&mut host);
    let reply = host.handle(&chunk_request(232, 24)).expect("in range");
    assert_eq!(&reply[..7], &[cmd::SCREEN, 0x04, 232, 0, 0, 0, 24]);
    assert_eq!(host.screen_upload().map(|p| (p.state, p.sent)), Some((ScreenUploadState::Sending, 256)));
}

/// A fixture GIF: width, height, frames, delay, RGBA, the reference's file and its announced size.
fn gif_case(fx: &Value, i: usize) -> (u16, u16, u16, u16, Vec<u8>, String, u32) {
    let case = &fx["screen_gifs"][i];
    let n = |j: usize| u16::try_from(case[j].as_u64().expect("a number")).expect("small");
    let announce = u32::try_from(case[6].as_u64().expect("announce")).expect("small");
    (
        n(0),
        n(1),
        n(2),
        n(3),
        from_hex(case[4].as_str().expect("rgba")),
        case[5].as_str().expect("file").into(),
        announce,
    )
}

#[test]
fn gifs_match_the_reference() {
    // Frames back to back, one delay, no alpha, `user.gif` (`protocol.py:287-292`, `gui.py:99-140`); announced with 3
    // bytes a pixel (`gui.py:137-138`), which for the 10×10 GIF is more than its file.
    let fx = fixtures();
    assert_eq!(fx["screen_max_frames"].as_u64(), Some(u64::from(SCREEN_MAX_FRAMES)));
    let mut sizes = Vec::new();
    for i in 0..2 {
        let (width, height, frames, delay, rgba, file, announce) = gif_case(&fx, i);
        let gif = ScreenFile::animated(width, height, frames, delay, &rgba).expect("valid");
        assert_eq!(to_hex(gif.bytes()), file, "{width}x{height}x{frames}");
        assert_eq!(gif.announce(), announce, "{width}x{height}x{frames}");
        sizes.push((gif.bytes().len(), gif.announce()));
    }
    assert_eq!(sizes, [(256, 256), (768, 1024)]);
    let (.., file, _) = gif_case(&fx, 0);
    let file = from_hex(&file);
    assert_eq!(&file[28..32], &[3, 0, 100, 0], "3 frames, 100 ms");
    assert_eq!(file[32], 0, "no alpha");
}

#[test]
fn gifs_are_validated() {
    let frames = |w: u16, h: u16, n: usize| vec![0; usize::from(w) * usize::from(h) * 4 * n];
    assert_eq!(ScreenFile::animated(2, 2, 0, 50, &[]), Err(ScreenProblem::Frames(0)));
    assert_eq!(ScreenFile::animated(1, 1, 121, 50, &frames(1, 1, 121)), Err(ScreenProblem::Frames(121)));
    assert_eq!(
        ScreenFile::animated(2, 2, 3, 50, &frames(2, 2, 2)),
        Err(ScreenProblem::PixelBuffer { expected: 48, actual: 32 })
    );
    assert_eq!(ScreenFile::animated(241, 1, 1, 50, &frames(241, 1, 1)), Err(ScreenProblem::Width(241)));
    // The reference falls back to a delay of 0 when no frame has one; the field is a u16 of milliseconds.
    assert!(ScreenFile::animated(1, 1, 1, 0, &frames(1, 1, 1)).is_ok());
    assert!(ScreenFile::animated(1, 1, 1, u16::MAX, &frames(1, 1, 1)).is_ok());
    // The largest GIF: 120 full-screen frames, announced at 3 bytes a pixel.
    let full = ScreenFile::animated(240, 135, 120, 100, &frames(240, 135, 120)).expect("valid");
    assert_eq!(full.bytes().len(), (41 + 240 * 135 * 2 * 120usize).div_ceil(256) * 256);
    assert_eq!(full.announce(), (41 + 240 * 135 * 3 * 120u32).div_ceil(256) * 256);
}

#[test]
fn a_gif_upload_matches_the_reference_and_stops_at_the_real_file_end() {
    let fx = fixtures();
    let (width, height, frames, delay, rgba, ..) = gif_case(&fx, 1);
    let gif = || ScreenFile::animated(width, height, frames, delay, &rgba).expect("valid");
    let mut host = active_host(factory(), [2, 5, 9]);
    assert_eq!(
        host.screen_packet(ScreenCommand::Start(gif())),
        Some(packet(&fx, "screen_gif_start")),
        "1024 announced"
    );
    for step in fx["screen_gif_exchange"].as_array().expect("steps") {
        let request: Packet = from_hex(step[0].as_str().expect("hex")).try_into().expect("one packet");
        let reply: Packet = from_hex(step[1][0].as_str().expect("hex")).try_into().expect("one packet");
        assert_eq!(host.handle(&request), Some(reply), "reply to {}", step[0]);
    }
    assert_eq!(host.screen_upload().map(|p| (p.state, p.sent, p.total)), Some((ScreenUploadState::Done, 768, 768)));

    // Past the file's 768 bytes but inside the announced 1024: the reference would send zeros (`protocol.py:445`);
    // here the upload fails with a cancel and no data goes out.
    for (offset, length) in [(768, 24), (760, 24), (1000, 24)] {
        let mut host = active_host(factory(), [2, 5, 9]);
        host.screen_packet(ScreenCommand::Start(gif())).expect("active");
        let header = host.handle(&screen_request(&[0x01])).expect("the header");
        assert_eq!(&header[22..26], &768u32.to_le_bytes(), "the header gives the real length");
        assert_eq!(host.handle(&chunk_request(offset, length)), Some(packet(&fx, "screen_cancel")), "{offset}");
        assert_eq!(host.screen_upload().map(|p| p.state), Some(ScreenUploadState::Failed { offset, length }));
    }
}

#[test]
fn a_firmware_request_during_an_upload_still_halts_and_drops_it() {
    let fx = fixtures();
    for stop in [pkt(&[cmd::FIRMWARE_REQUEST]), pkt(&[cmd::FIRMWARE_CHUNK, 0, 0, 0, 0, 25]), heartbeat([2, 5, 8])] {
        let mut host = active_host(factory(), [2, 5, 9]);
        host.screen_packet(ScreenCommand::Start(small_png(&fx))).expect("active");
        host.handle(&screen_request(&[0x01])).expect("the header");
        assert_eq!(host.handle(&stop), None);
        assert!(host.halt().is_some(), "{:02x} halts", stop[0]);
        assert_eq!(host.mode(), Mode::Listen);
        assert_eq!(host.screen_upload(), None, "the upload is dropped");
        assert_eq!(host.handle(&chunk_request(0, 24)), None);
        assert_eq!(host.handle(&screen_request(&[0x05])), None);
        assert_eq!(host.screen_packet(ScreenCommand::Cancel), None, "a halted host sends nothing");
        assert_eq!(host.screen_packet(ScreenCommand::Start(small_png(&fx))), None);
        assert_eq!(host.handle(&heartbeat([2, 5, 9])), None);
    }
}

#[test]
fn the_hello_is_the_same_during_a_screen_upload() {
    let fx = fixtures();
    let p = factory();
    let mut host = active_host(p.clone(), [2, 5, 9]);
    let mut body = vec![cmd::HEARTBEAT, 2, 5, 9];
    body.extend(p.crcs().iter().flat_map(|crc| crc.to_le_bytes()));
    body.push(0);
    let hello = pkt(&body);
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "before");
    host.screen_packet(ScreenCommand::Start(small_png(&fx))).expect("active");
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "waiting");
    host.handle(&screen_request(&[0x01])).expect("the header");
    host.handle(&chunk_request(0, 24)).expect("a chunk");
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "sending");
    host.handle(&screen_request(&[0x05])).expect("the end");
    assert_eq!(host.handle(&heartbeat([2, 5, 9])), Some(hello), "after");
}
