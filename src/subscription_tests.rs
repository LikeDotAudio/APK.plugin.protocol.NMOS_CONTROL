// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Grains, decoded off messages recorded from this bench's registry.
//!
//! A test that needs the rig up is a test that passes silently when the rig is
//! down, which is worse than no test — the same rule the examples in this crate
//! are examples for. The end-to-end walk is `examples/watch_registry.rs`.
//!
//! **These fixtures are transcribed from real grains, and that matters here more
//! than usual.** The first version of this module read `is_sync` off the
//! timestamps, and its test passed — because the fixture had been invented from
//! the same wrong belief as the code. The shapes below were captured off
//! `http://127.0.0.1:3211` on 2026-09-05 and are what the registry sends.

use super::*;

/// The first grain off a fresh subscription to `/nodes` — four nodes, quiet,
/// nothing after it. **Every item carries both `pre` and `post`, and they are
/// equal**, and `origin_timestamp` equals `sync_timestamp`. An ordinary change
/// grain from the same registry is identical in all three respects, which is why
/// `is_sync` cannot be read from here.
const STATE_GRAIN: &str = r#"{
  "grain_type": "event",
  "source_id": "7fd16f9a-1866-5e6e-bea8-eb51b67dbb19",
  "flow_id": "92fa1d23-29ea-44ec-b0fd-fb4a293da3ab",
  "origin_timestamp": "1788661817:839467870",
  "sync_timestamp": "1788661817:839467870",
  "creation_timestamp": "1788661817:839495262",
  "rate": { "denominator": 1, "numerator": 0 },
  "duration": { "denominator": 1, "numerator": 0 },
  "grain": {
    "type": "urn:x-nmos:format:data.event",
    "topic": "/nodes/",
    "data": [
      { "path": "aaaaaaaa-0000-4000-8000-000000000001",
        "pre":  { "id": "aaaaaaaa-0000-4000-8000-000000000001", "label": "node A" },
        "post": { "id": "aaaaaaaa-0000-4000-8000-000000000001", "label": "node A" } },
      { "path": "aaaaaaaa-0000-4000-8000-000000000002",
        "pre":  { "id": "aaaaaaaa-0000-4000-8000-000000000002", "label": "node B" },
        "post": { "id": "aaaaaaaa-0000-4000-8000-000000000002", "label": "node B" } }
    ]
  }
}"#;

/// One of each kind that is actually news.
const CHANGED: &str = r#"{
  "grain_type": "event",
  "origin_timestamp": "1788661930:0",
  "sync_timestamp": "1788661930:0",
  "grain": {
    "type": "urn:x-nmos:format:data.event",
    "topic": "/receivers/",
    "data": [
      { "path": "bbbbbbbb-0000-4000-8000-000000000001",
        "post": { "id": "bbbbbbbb-0000-4000-8000-000000000001", "label": "MON A" } },
      { "path": "bbbbbbbb-0000-4000-8000-000000000002",
        "pre":  { "id": "bbbbbbbb-0000-4000-8000-000000000002", "label": "old" },
        "post": { "id": "bbbbbbbb-0000-4000-8000-000000000002", "label": "new" } },
      { "path": "bbbbbbbb-0000-4000-8000-000000000003",
        "pre":  { "id": "bbbbbbbb-0000-4000-8000-000000000003", "label": "gone" } },
      { "path": "bbbbbbbb-0000-4000-8000-000000000004",
        "pre":  { "id": "bbbbbbbb-0000-4000-8000-000000000004", "label": "same" },
        "post": { "id": "bbbbbbbb-0000-4000-8000-000000000004", "label": "same" } }
    ]
  }
}"#;

#[test]
fn a_restatement_is_not_a_modification() {
    // The finding this variant exists for: on this bench EVERY item of EVERY
    // grain had `pre` equal to `post`, because a heartbeat re-registration
    // restates a resource identically and the registry forwards it. A
    // controller that re-routes on `Modified` re-routes its whole registry
    // every heartbeat.
    let batch = parse_grain(STATE_GRAIN).expect("state grain parses");
    assert_eq!(batch.topic, "/nodes/");
    assert_eq!(batch.events.len(), 2);
    assert!(batch.events.iter().all(|e| e.change == Change::Restated));
    assert_eq!(batch.changes().count(), 0, "nothing here is news");
}

#[test]
fn parse_grain_never_claims_to_know_whether_a_grain_is_the_state() {
    // It cannot: the state grain and a change grain are identical in every
    // field. Returning `false` is the honest answer, and `EventStream` is what
    // supplies the real one.
    assert!(!parse_grain(STATE_GRAIN).unwrap().is_sync);
    assert!(!parse_grain(CHANGED).unwrap().is_sync);
}

#[test]
fn the_timestamps_do_not_separate_them() {
    // Guarding the correction rather than the code: if somebody reaches for the
    // timestamps again, this says why not. Both fixtures are real, both have
    // matching timestamps, and one of them is the state and one is not.
    for grain in [STATE_GRAIN, CHANGED] {
        let parsed: serde_json::Value = serde_json::from_str(grain).unwrap();
        assert_eq!(
            parsed["origin_timestamp"], parsed["sync_timestamp"],
            "this registry matches them on every grain, so they decide nothing"
        );
    }
}

#[test]
fn added_modified_restated_and_removed_are_told_apart() {
    let batch = parse_grain(CHANGED).expect("change grain parses");
    let kinds: Vec<Change> = batch.events.iter().map(|e| e.change).collect();
    assert_eq!(
        kinds,
        vec![Change::Added, Change::Modified, Change::Removed, Change::Restated]
    );
    assert_eq!(batch.changes().count(), 3, "the restatement is not news");

    let removed = &batch.events[2];
    assert!(removed.post.is_none());
    assert_eq!(
        removed.pre.as_ref().unwrap()["label"], "gone",
        "a removal carries what was there, which is the only record of it left"
    );
}

#[test]
fn an_explicit_null_is_absent_not_present() {
    // A JSON layer between the registry and here may fill in the omitted key.
    // Treating `"post": null` as a value turns every removal into a
    // modification, and does it silently.
    let nulled = r#"{
      "grain": { "topic": "/senders/", "data": [
        { "path": "x", "pre": { "id": "x" }, "post": null } ] } }"#;
    let batch = parse_grain(nulled).expect("parses");
    assert_eq!(batch.events[0].change, Change::Removed);
    assert!(batch.events[0].post.is_none());
}

#[test]
fn an_event_with_neither_side_is_refused() {
    let empty = r#"{ "grain": { "topic": "/senders/", "data": [ { "path": "x" } ] } }"#;
    let error = parse_grain(empty).expect_err("says nothing happened");
    assert!(
        matches!(error, NmosError::Malformed(ref why) if why.contains("nothing happened")),
        "got {error:?}"
    );
}

#[test]
fn a_message_that_is_not_a_grain_is_refused_by_name() {
    for (message, want) in [
        (r#"{"hello":1}"#, "no `grain`"),
        (r#"{"grain":{"data":[]}}"#, "no `topic`"),
        (r#"{"grain":{"topic":"/senders/"}}"#, "no `data` array"),
    ] {
        let error = parse_grain(message).expect_err(message);
        assert!(
            matches!(error, NmosError::Malformed(ref why) if why.contains(want)),
            "{message} -> {error:?}, wanted {want}"
        );
    }
    assert!(matches!(
        parse_grain("not json").expect_err("not json"),
        NmosError::Malformed(_)
    ));
}

#[test]
fn wss_is_refused_before_the_handshake_and_says_why() {
    // Built without a TLS stack on purpose. Failing here, with the reason, beats
    // failing inside tungstenite with a transport error that reads like the
    // network is down.
    //
    // `map(|_| ())` rather than deriving Debug on the stream: a Debug for a live
    // socket is a thing nobody wants printed in a panic, and this line would be
    // the only reason it existed.
    let error = EventStream::connect_at("wss://registry.example:443/x-nmos/query/v1.3/ws")
        .map(|_| ())
        .expect_err("no TLS stack");
    let text = error.to_string();
    assert!(text.contains("TLS"), "{text}");
    assert!(text.contains("Cargo.toml"), "the message names the fix: {text}");
}

#[test]
fn the_specification_defaults_are_the_polite_ones() {
    let specification = SubscriptionSpecification::new("/senders");
    assert_eq!(specification.resource_path, "/senders");
    assert_eq!(specification.max_update_rate_ms, 100, "the figure IS-04-04 uses");
    assert!(
        !specification.persist,
        "a controller that crashes must not leave state on somebody else's registry"
    );
}
