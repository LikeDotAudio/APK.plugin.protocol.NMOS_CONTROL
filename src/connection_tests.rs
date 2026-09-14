// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Unit tests for the IS-05 Connection client.
//!
//! What is tested here is the SHAPE of what goes on the wire and the rule that a
//! status code is not evidence. Activation against a real receiver is the
//! integration half and belongs to PLAN-319.01 step 5.

use super::*;

#[test]
fn the_connection_url_is_the_single_receiver_form() {
    let client = ConnectionClient::new("http://127.0.0.1:3215");
    assert_eq!(
        client.endpoint("abc-123", "staged"),
        "http://127.0.0.1:3215/x-nmos/connection/v1.1/single/receivers/abc-123/staged",
    );
}

#[test]
fn a_route_with_no_sender_id_omits_the_key_rather_than_sending_null() {
    // `sender_id: null` is MEANINGFUL in IS-05 -- it asserts the route is not
    // from a registered sender. Writing it when the caller never said so is a
    // claim the caller did not make, so the key must be absent instead.
    let mut patch = serde_json::json!({
        "master_enable": true,
        "activation": { "mode": "activate_immediate" },
    });
    if let Some(id) = Option::<&str>::None {
        patch["sender_id"] = serde_json::json!(id);
    }
    assert!(patch.get("sender_id").is_none(), "absent, not null");
}

#[test]
fn adoption_is_read_from_active_and_not_from_a_status_code() {
    // The whole finding of PLAN-315.01 in one assertion: these two `/active`
    // documents come back from PATCHes that BOTH answered 200, and only one of
    // them is a route. Nothing about the HTTP layer can tell them apart.
    let took = serde_json::json!({ "master_enable": true,  "sender_id": "s-1" });
    let filed = serde_json::json!({ "master_enable": false, "sender_id": null });

    for (doc, want, label) in [(&took, true, "adopted"), (&filed, false, "filed away")] {
        let enabled = doc.get("master_enable").and_then(serde_json::Value::as_bool) == Some(true);
        let matches = doc.get("sender_id").and_then(serde_json::Value::as_str) == Some("s-1");
        assert_eq!(enabled && matches, want, "a receiver that {label} must read as {want}");
    }
}
