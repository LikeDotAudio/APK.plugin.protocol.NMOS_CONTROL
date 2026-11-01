// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Rows built from captured registry JSON. No broker, no network.
//!
//! The fixtures are the shapes this bench's own registry actually answers with:
//! `nmos-cpp` for the node, and `POD.protocols/PROTOCOL.discovery.NMOS/SRC/bridge/` for the device
//! and its endpoints.

use super::*;
use apkaudio_contracts::topics;
use serde_json::json;

fn bridge_node() -> Value {
    json!({
        "id": "0c5335ac-a6c9-5f4e-89b1-765ab91d252f",
        "label": "APK:audio:DataBus",
        "api": {
            "versions": ["v1.3"],
            "endpoints": [{ "host": "nmos-bridge", "port": 3218, "protocol": "http" }]
        }
    })
}

fn element_device(id: &str, label: &str) -> Value {
    json!({
        "id": id,
        "label": label,
        "node_id": "0c5335ac-a6c9-5f4e-89b1-765ab91d252f",
        "tags": { "apk.audio/origin": ["baremetal"] }
    })
}

#[test]
fn a_registered_device_becomes_one_row_addressed_at_its_node() {
    let rows = rows_from(
        &[bridge_node()],
        &[element_device("dev-1", "APK:audio:HAL_Fader")],
        &[json!({ "id": "s1", "device_id": "dev-1" })],
        &[json!({ "id": "r1", "device_id": "dev-1" })],
    );
    assert_eq!(rows.len(), 1);
    let Row { prefix, fields, legacy_prefix } = &rows[0];
    // Keyed by the device id ALONE: the node's address is a field.
    assert_eq!(prefix, "APK.audio/System/Protocols/nmos/Device/dev-1");
    assert_eq!(legacy_prefix.as_deref(), Some("APK.audio/System/Protocols/nmos/Device/nmos-bridge_3218_dev-1"));
    assert_eq!(fields["addresses"], "nmos-bridge");
    assert_eq!(fields["service"], "APK:audio:HAL_Fader");
    assert_eq!(fields["role"], "Device");
    assert_eq!(fields["senders"], "1");
    assert_eq!(fields["receivers"], "1");
    assert_eq!(fields["host"], "nmos-bridge");
    assert_eq!(fields["port"], "3218");
    assert_eq!(fields["api_versions"], "v1.3");
    assert_eq!(fields["last_online"], presence::ONLINE_NOW);
    // Whose row this is — the node that registered it, not a MAC lookup that
    // a Device has no address to feed.
    assert_eq!(fields["vendor"], "APK:audio:DataBus");
}

#[test]
fn endpoint_counts_are_per_device_and_not_the_registrys_total() {
    // The failure this guards: counting the collection rather than the rows
    // belonging to each device puts the mock node's 55 senders on a fader.
    let rows = rows_from(
        &[bridge_node()],
        &[element_device("dev-1", "one"), element_device("dev-2", "two")],
        &[
            json!({ "id": "s1", "device_id": "dev-1" }),
            json!({ "id": "s2", "device_id": "dev-2" }),
            json!({ "id": "s3", "device_id": "dev-2" }),
        ],
        &[],
    );
    let counts: BTreeMap<&str, &str> = rows
        .iter()
        .map(|r| (r.fields["service"].as_str(), r.fields["senders"].as_str()))
        .collect();
    assert_eq!(counts["one"], "1");
    assert_eq!(counts["two"], "2");
    for Row { fields, .. } in &rows {
        assert_eq!(fields["receivers"], "0", "an absent collection is 0, not blank");
    }
}

#[test]
fn a_device_whose_node_is_missing_is_skipped_rather_than_given_a_blank_address() {
    // A registry mid-write. A row with no host reads on the panel as a device
    // that cannot be reached, which is a different and wrong finding.
    let rows = rows_from(&[], &[element_device("dev-1", "orphan")], &[], &[]);
    assert!(rows.is_empty());
}

#[test]
fn absent_authorization_is_a_question_mark_and_not_a_claim() {
    let rows = rows_from(&[bridge_node()], &[element_device("dev-1", "x")], &[], &[]);
    assert_eq!(rows[0].fields["api_auth"], "?");

    let mut node = bridge_node();
    node["api"]["endpoints"][0]["authorization"] = json!(false);
    let rows = rows_from(&[node], &[element_device("dev-1", "x")], &[], &[]);
    assert_eq!(rows[0].fields["api_auth"], "NONE");
}

#[test]
fn every_row_fills_in_every_column_the_publisher_walks() {
    // A key in DEVICE_KEYS with no field behind it is a column that silently
    // never publishes, which is how a table comes to have a header and no data.
    let rows = rows_from(&[bridge_node()], &[element_device("dev-1", "x")], &[], &[]);
    for key in DEVICE_KEYS {
        assert!(rows[0].fields.contains_key(key), "{key} is walked but never built");
    }
}

/// The same device seen through a node whose address changed (DHCP), or
/// re-registered by another node, is the same row — identity is the IS-04
/// device id, never the node's host (audit 2026-10-30).
#[test]
fn a_node_address_change_does_not_rekey_the_device() {
    let mut moved = bridge_node();
    moved["api"]["endpoints"] = json!([
        { "host": "10.0.0.9", "port": 3300, "protocol": "http" },
        { "host": "fd00::9", "port": 3300, "protocol": "http" },
        { "host": "10.0.0.9", "port": 3301, "protocol": "https" }
    ]);
    let before = rows_from(&[bridge_node()], &[element_device("dev-1", "x")], &[], &[]);
    let after = rows_from(&[moved], &[element_device("dev-1", "x")], &[], &[]);
    assert_eq!(before[0].prefix, after[0].prefix);
    assert_eq!(after[0].fields["host"], "10.0.0.9");
    assert_eq!(after[0].fields["port"], "3300");
    // Every endpoint host the node offers, once each.
    assert_eq!(after[0].fields["addresses"], "10.0.0.9, fd00::9");
}

/// What the agent's publishing functions actually put on the bus.
#[derive(Default)]
struct Recorder(std::cell::RefCell<Vec<(String, Vec<u8>)>>);
impl RowSink for Recorder {
    fn keep(&self, topic: &str, payload: &[u8]) {
        self.0.borrow_mut().push((topic.to_string(), payload.to_vec()));
    }
}

/// THE ROW AS PUBLISHED: retained on change only, and a departure (or a
/// pre-audit key) deletes exactly the subtree — every DEVICE_KEYS leaf plus
/// `online_since`, nothing else.
#[test]
fn rows_are_kept_on_change_and_cleared_whole() {
    let sink = Recorder::default();
    let mut published = HashMap::new();
    let mut arrived = presence::Presence::new();
    let p = "APK.audio/System/Protocols/nmos/Device/dev-1";
    publish_if_changed(&sink, &mut published, &format!("{p}/role"), "Device");
    publish_if_changed(&sink, &mut published, &format!("{p}/role"), "Device");
    assert_eq!(sink.0.borrow().as_slice(), &[(format!("{p}/role"), b"Device".to_vec())]);

    sink.0.borrow_mut().clear();
    clear_row(&sink, &mut published, &mut arrived, p);
    let mut expected: Vec<String> = DEVICE_KEYS.iter().map(|k| format!("{p}/{k}")).collect();
    expected.push(format!("{p}/{}", presence::ONLINE_SINCE_KEY));
    let cleared: Vec<String> = sink.0.borrow().iter().map(|(t, v)| {
        assert!(v.is_empty(), "a clear is the empty retained payload");
        t.clone()
    }).collect();
    assert_eq!(cleared, expected);
    assert!(published.is_empty(), "a cleared row is forgotten, so it would be said again");

    sink.0.borrow_mut().clear();
    forget_legacy(&sink, "APK.audio/System/Protocols/nmos/Device/nmos-bridge_3218_dev-1");
    assert_eq!(sink.0.borrow().len(), expected.len());
    assert!(sink.0.borrow().iter().all(|(t, v)| t.contains("nmos-bridge_3218_dev-1/") && v.is_empty()));
}

/// The row schema the shell NMOS panel and the mDNS rows share: every
/// topic parses as the contract's Protocols family, and `role` is `Device`
/// (the only field telling these rows from PLUGIN.NMOS's Node/Query/
/// Registration/System rows in the same table).
#[test]
fn the_device_row_schema() {
    let rows = rows_from(&[bridge_node()], &[element_device("dev-1", "x")], &[], &[]);
    assert_eq!(
        DEVICE_KEYS,
        ["service", "role", "senders", "receivers", "vendor", "api_versions", "api_proto", "api_auth", "host", "port", "addresses", "last_online"]
    );
    assert_eq!(rows[0].fields.keys().copied().collect::<HashSet<_>>(), DEVICE_KEYS.into_iter().collect());
    assert_eq!(rows[0].fields["role"], "Device");
    // THE CONTRACT'S ROW (apkaudio_contracts::nmos_rows, contracts 7763d73b6):
    // the columns plus the appended `online_since` are exactly the Device
    // writer's keys, and this row passes row_problems.
    let mut published: Vec<&str> = DEVICE_KEYS.to_vec();
    published.push(presence::ONLINE_SINCE_KEY);
    assert_eq!(published, apkaudio_contracts::nmos_rows::DEVICE_KEYS);
    assert_eq!(apkaudio_contracts::nmos_rows::writer_of("Device"), Some(apkaudio_contracts::nmos_rows::Writer::Device));
    assert_eq!(apkaudio_contracts::nmos_rows::row_problems(&rows[0].fields["role"], published.iter().copied()), Vec::<String>::new());
    assert_eq!(rows[0].prefix, apkaudio_contracts::nmos_rows::device_prefix("dev-1").unwrap());
    for key in DEVICE_KEYS {
        let topic = format!("{}/{key}", rows[0].prefix);
        assert!(matches!(topics::parse(&topic), topics::ParsedTopic::Protocols { .. }), "{topic}");
    }
}

#[test]
fn the_query_base_is_the_registrys_query_port_by_default() {
    // Not 3210. That is Registration, which is write-side and answers no GET
    // for a collection — pointing this agent at it yields an empty table and a
    // 404 that reads like an empty registry.
    if std::env::var("APK_NMOS_QUERY_URL").is_ok() || std::env::var("APK_NMOS_REGISTRY_HOST").is_ok()
    {
        return;
    }
    assert_eq!(query_base_with(|| None), "http://127.0.0.1:3211");
}

#[test]
fn a_registry_found_by_unicast_dns_sd_is_used_only_when_none_was_named() {
    let set = |k: &str| std::env::var(k).is_ok_and(|v| !v.trim().is_empty());
    if set("APK_NMOS_QUERY_URL") || set("APK_NMOS_REGISTRY_HOST") {
        return;
    }
    assert_eq!(query_base_with(|| Some("http://10.9.8.7:8235".into())), "http://10.9.8.7:8235");
}

/// Unreachable is dead: a registry that stops answering must not leave its
/// retained rows on the bus for ever, and one missed poll is not a departure.
#[test]
fn rows_of_a_silent_registry_are_cleared_after_the_trust_ttl() {
    let s = Settings::from_ini(CONFIG_INI).unwrap();
    assert!(!s.rows_outlived(s.poll));
    assert!(!s.rows_outlived(s.unanswered_clear - Duration::from_secs(1)));
    assert!(s.rows_outlived(s.unanswered_clear));
}

// RP-14: the intervals are config.ini keys, and the shipped values are the
// ones the wiki states (15 s poll, 300 s trust TTL).
#[test]
fn the_shipped_config_names_both_intervals() {
    let s = Settings::from_ini(CONFIG_INI).unwrap();
    assert_eq!(s.poll, Duration::from_secs(15));
    assert_eq!(s.unanswered_clear, Duration::from_secs(300));
    assert!(s.enabled);
}

#[test]
fn a_missing_or_bad_interval_is_named() {
    assert!(Settings::from_ini("[nmos-control]\nunanswered_clear_s = 300\n").unwrap_err().contains("poll_s"));
    assert!(Settings::from_ini("[nmos-control]\npoll_s = 15\n").unwrap_err().contains("unanswered_clear_s"));
    assert!(Settings::from_ini("[nmos-control]\npoll_s = soon\nunanswered_clear_s = 300\n").unwrap_err().contains("poll_s"));
    assert!(Settings::from_ini("[nmos-control]\npoll_s = 0\nunanswered_clear_s = 300\n").is_err());
    assert!(Settings::from_ini("[nmos-control]\npoll_s = 60\nunanswered_clear_s = 30\n").is_err());
    // Another section's keys are not ours.
    assert!(Settings::from_ini("[other]\npoll_s = 15\nunanswered_clear_s = 300\n").is_err());
}

// RP-10: the state goes out through AgentReport, so Agent/* AND incoming/* carry
// the word, the detail and the interface leaf.
#[test]
fn state_is_published_through_the_agent_report() {
    let out = report_for(&Settings::from_ini(CONFIG_INI), "http://registry:3211");
    let topics: Vec<&str> = out.iter().map(|(t, _, _)| t.as_str()).collect();
    assert!(topics.contains(&"APK.audio/System/Protocols/nmos-control/Agent/state"));
    assert!(topics.contains(&"APK.audio/System/Protocols/nmos-control/incoming/state"));
    assert!(topics.contains(&"APK.audio/System/Protocols/nmos-control/incoming/detail"));
    let state = out.iter().find(|(t, _, _)| t.ends_with("/incoming/state")).unwrap();
    assert_eq!(state.1, b"listening".to_vec());
    assert!(out.iter().all(|(_, _, retain)| *retain));

    let off = report_for(&Settings::from_ini("[nmos-control]\nenabled = false\npoll_s = 15\nunanswered_clear_s = 300\n"), "");
    assert_eq!(off.iter().find(|(t, _, _)| t.ends_with("/Agent/state")).unwrap().1, b"unavailable".to_vec());
    let broken = report_for(&Settings::from_ini("[nmos-control]\n"), "");
    assert_eq!(broken.iter().find(|(t, _, _)| t.ends_with("/Agent/state")).unwrap().1, b"unavailable".to_vec());
}

// LOOSE-nmos-control-config: the key is obeyed, and the shipped file says true.
#[test]
fn the_shipped_config_enables_the_agent() {
    assert!(enabled_in(CONFIG_INI));
}

#[test]
fn enabled_false_disables_and_only_in_its_own_section() {
    assert!(!enabled_in("[nmos-control]\nenabled = false\n"));
    assert!(!enabled_in("[NMOS-CONTROL]\nenabled=False\n"));
    assert!(!enabled_in("[nmos-control]\nenabled = flase\n"));
    assert!(enabled_in("[nmos-control]\nenabled = TRUE\n"));
    assert!(enabled_in("[other]\nenabled = false\n[nmos-control]\n"));
    assert!(enabled_in("# enabled = false\n[nmos-control]\n"));
    assert!(enabled_in(""));
}

// ROAD-3470 — Plugin-NMOS_CONTROL at 54-98% CPU on an idle bench. The bench
// registry holds 11,844 Devices and 11,898 senders and receivers each; every
// 15 s pass rebuilt every Discovery record by scanning all senders and
// receivers per Device (8.1 s of one core in release). These pin the fix.

/// A registry the bench's size: `n` Devices on one node, one versioned
/// sender, receiver and flow each.
/// nodes, devices, senders, receivers, flows.
type Registry = (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>);

fn bench_registry(n: usize) -> Registry {
    let nodes = vec![json!({"id": "n1", "version": "1:0", "label": "APK:audio:DataBus",
        "api": {"versions": ["v1.3"], "endpoints": [{"host": "nmos-bridge", "port": 3218, "protocol": "http"}]}})];
    let devices = (0..n).map(|i| json!({"id": format!("d{i}"), "version": "1:0", "node_id": "n1", "label": format!("Element {i}")})).collect();
    let senders = (0..n).map(|i| json!({"id": format!("s{i}"), "version": "1:0", "device_id": format!("d{i}"), "flow_id": format!("f{i}")})).collect();
    let receivers = (0..n).map(|i| json!({"id": format!("r{i}"), "version": "1:0", "device_id": format!("d{i}")})).collect();
    let flows = (0..n).map(|i| json!({"id": format!("f{i}"), "version": "1:0", "format": "urn:x-nmos:format:audio"})).collect();
    (nodes, devices, senders, receivers, flows)
}

/// The cadence is config.ini's: a whole `poll_s` of rest after every pass,
/// so a pass is never followed straight by another.
#[test]
fn the_agent_rests_one_whole_poll_s_between_passes() {
    let s = Settings::from_ini(CONFIG_INI).unwrap();
    assert_eq!(rest(&s), Duration::from_secs(15));
    let fast = Settings::from_ini("[nmos-control]\npoll_s = 3\nunanswered_clear_s = 300\n").unwrap();
    assert_eq!(rest(&fast), Duration::from_secs(3), "the rest follows the key, not a constant");
}

/// AN IDLE REGISTRY COSTS NO BUILD AND NO PUBLISH. Ten passes over the same
/// read build once; the passes after it are handed the same snapshot, and
/// the row walk (were it run) would publish nothing.
#[test]
fn an_unchanged_registry_is_built_once_and_says_nothing_more() {
    let (n, d, s, r, f) = bench_registry(50);
    let mut slot = None;
    let mut builds = 0;
    for _ in 0..10 {
        let (_, rebuilt) = Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f);
        builds += usize::from(rebuilt);
    }
    assert_eq!(builds, 1, "nothing changed, so nothing is built after the first pass");
    let snap = slot.as_ref().unwrap();
    assert_eq!((snap.rows.len(), snap.sightings.len()), (50, 50));

    let sink = Recorder::default();
    let (mut published, mut arrived, mut legacy) = (HashMap::new(), presence::Presence::new(), HashSet::new());
    publish_rows(&sink, &snap.rows, &mut published, &mut arrived, &mut legacy);
    let first = sink.0.borrow().len();
    assert!(first > 0);
    publish_rows(&sink, &snap.rows, &mut published, &mut arrived, &mut legacy);
    assert_eq!(sink.0.borrow().len(), first, "a second walk of the same rows publishes nothing");
}

/// Any change the registry makes is a rebuild: a resource's version moving
/// (IS-04 moves it on every change), one leaving, or one arriving.
#[test]
fn a_registry_change_rebuilds() {
    let (n, mut d, s, mut r, f) = bench_registry(5);
    let mut slot = None;
    assert!(Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f).1);

    r[2]["version"] = json!("2:0");
    r[2]["subscription"] = json!({"sender_id": "s0", "active": true});
    let (snap, rebuilt) = Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f);
    assert!(rebuilt, "a receiver that changed its subscription");
    let rec = snap.sightings[2].1.record(0).unwrap();
    assert_eq!(rec.extra.unwrap().nmos.unwrap().receivers[0].subscribed_sender.as_deref(), Some("s0"));

    d.pop();
    let (snap, rebuilt) = Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f);
    assert!(rebuilt, "a Device that left");
    assert_eq!(snap.rows.len(), 4);

    assert!(!Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f).1, "and then quiet again");
    assert!(Snapshot::refresh(&mut slot, &n, &d, &s, &r, &[]).1, "a flows read that failed is a change too");
}

/// THE BENCH, AT SCALE. 12,000 Devices: the build is linear (it was
/// devices x endpoints, minutes in a debug build), and the pass after it,
/// with nothing changed, is a digest of the read and no build at all.
#[test]
fn a_bench_sized_registry_builds_in_linear_time_and_idles_for_the_cost_of_a_digest() {
    let (n, d, s, r, f) = bench_registry(12_000);
    let mut slot = None;
    let t = std::time::Instant::now();
    let (snap, rebuilt) = Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f);
    let built_in = t.elapsed();
    assert!(rebuilt);
    assert_eq!(snap.sightings.len(), 12_000);
    let t = std::time::Instant::now();
    assert!(!Snapshot::refresh(&mut slot, &n, &d, &s, &r, &f).1);
    let idle_in = t.elapsed();
    println!("12,000 Devices: built in {built_in:?}, idle pass in {idle_in:?}");
    assert!(built_in < Duration::from_secs(5), "build took {built_in:?}: no longer linear?");
    assert!(idle_in < built_in, "an idle pass ({idle_in:?}) must cost less than a build ({built_in:?})");
}

/// The manifest the binary compiles in parses, declares the loopback port and
/// lists every key of config.ini's [nmos-control] as read (ROAD-3478).
#[test]
fn the_compiled_in_manifest_parses_and_reads_every_config_key() {
    let manifest = apkaudio_contracts::embedded_manifest!().expect("agent.toml parses");
    assert_eq!(manifest.name, "nmos-control");
    assert_eq!(manifest.telemetry_port, 8207);
    let config = apk_plugin_runner::ini_to_json(include_str!("../config.ini"));
    let keys: Vec<&str> = config["nmos-control"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(manifest.unread_config_keys(keys), Some(0), "a [nmos-control] key nothing reads");
}
