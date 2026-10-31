// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Each registered Device as a Discovery record — WITH its senders and receivers.
//!
//! The registry agent reads every sender and receiver to count them, and the
//! counts are all its rows carry. That is enough for a table and useless to a
//! console: SPOG (WEB.SPOG ui/console/discovered.ts) builds its sources and
//! destinations from the Discovery Engine's setup, and the engine builds the
//! setup from `Discovery/{protocol}/{deviceId}` records
//! (DISCOVERY.Engine state/report/setup.rs). So each Device is also said as a
//! sighting under its own protocol, `nmos_device`, carrying
//! `extra.nmos` (contracts 0.7.0): its senders (the outputs) and receivers (the
//! inputs), each with its label, its IS-04 format, its transport, and — for a
//! receiver — the sender it is subscribed to.
//!
//! `nmos_device`, NOT `nmos`: `apkaudio-nmos` already hunts `nmos` (the APIs it
//! hears on mDNS), and two hunters on one token would retract each other's
//! documents. Identity is the Device's IS-04 id (the D2 serial), never the
//! node's address. The runner (`apk_plugin_runner::presence`) writes the status,
//! record and proof and retracts them on `gone`; this file only says what a
//! Device is.
//!
//! A sender's format lives on its FLOW in IS-04; `flows` is read best-effort by
//! the caller, and a sender whose flow was not in that read carries no format
//! rather than a guess.

use apkaudio_contracts::device_publish::Sighting;
use apkaudio_contracts::r#gen::device_record::{
    DeviceRecordExtra, DeviceRecordExtraNmos, DeviceRecordExtraNmosReceiversItem,
    DeviceRecordExtraNmosSendersItem,
};
use apkaudio_contracts::topics::sanitize_segment;
use serde_json::Value;
use std::collections::HashMap;

/// The protocol token these records are said under. See the header.
pub const PROTOCOL: &str = "nmos_device";

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// `urn:x-nmos:device:generic` → `generic`.
fn urn_tail(v: &Value) -> String {
    v.as_str().and_then(|s| s.rsplit(':').next()).unwrap_or_default().to_string()
}

/// Senders or receivers grouped under the `device_id` each names, in the
/// order the registry listed them.
fn by_device(items: &[Value]) -> HashMap<&str, Vec<&Value>> {
    let mut grouped: HashMap<&str, Vec<&Value>> = HashMap::new();
    for item in items {
        if let Some(device_id) = item["device_id"].as_str() {
            grouped.entry(device_id).or_default().push(item);
        }
    }
    grouped
}

/// `(row prefix, sighting)` for every Device a row is made for — the same
/// prefix `rows_from` gives it, so the runner links the record to that row.
pub fn sightings_from(
    nodes: &[Value],
    devices: &[Value],
    senders: &[Value],
    receivers: &[Value],
    flows: &[Value],
) -> Vec<(String, Sighting)> {
    let node_by_id: HashMap<&str, &Value> = nodes.iter().filter_map(|n| Some((n["id"].as_str()?, n))).collect();
    let flow_format: HashMap<&str, String> = flows
        .iter()
        .filter_map(|f| Some((f["id"].as_str()?, text(&f["format"])?)))
        .collect();

    // ONE PASS EACH, INDEXED BY DEVICE (ROAD-3470). Filtering every sender and
    // receiver per Device was devices x (senders + receivers) map lookups:
    // 11,844 x 23,796 on the bench registry, 8.1 s of one core per 15 s poll
    // in release. Grouped once, a Device's own list is one lookup, and each
    // keeps the registry's order, so the record is the same as before.
    let sends_of = by_device(senders);
    let hears_of = by_device(receivers);

    let mut out = Vec::new();
    for device in devices {
        let Some(device_id) = device["id"].as_str() else { continue };
        let Some(node) = device["node_id"].as_str().and_then(|n| node_by_id.get(n)) else { continue };
        let host = node["api"]["endpoints"][0]["host"].as_str().unwrap_or_default();
        if host.is_empty() {
            continue;
        }
        let Ok(prefix) = apkaudio_contracts::nmos_rows::device_prefix(&sanitize_segment(device_id)) else {
            continue;
        };

        let sends: Vec<DeviceRecordExtraNmosSendersItem> = sends_of
            .get(device_id)
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let id = text(&s["id"])?;
                let flow_id = text(&s["flow_id"]);
                Some(DeviceRecordExtraNmosSendersItem {
                    label: text(&s["label"]).unwrap_or_else(|| id.clone()),
                    format: flow_id.as_deref().and_then(|f| flow_format.get(f).cloned()),
                    transport: text(&s["transport"]),
                    flow_id,
                    id,
                })
            })
            .collect();
        let hears: Vec<DeviceRecordExtraNmosReceiversItem> = hears_of
            .get(device_id)
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let id = text(&r["id"])?;
                Some(DeviceRecordExtraNmosReceiversItem {
                    label: text(&r["label"]).unwrap_or_else(|| id.clone()),
                    format: text(&r["format"]),
                    transport: text(&r["transport"]),
                    subscribed_sender: text(&r["subscription"]["sender_id"]),
                    id,
                })
            })
            .collect();

        let label = text(&device["label"]).unwrap_or_else(|| device_id.to_string());
        let sighting = Sighting::new(PROTOCOL, host)
            .class("NMOS Device")
            .made_by(node["label"].as_str().unwrap_or_default(), &urn_tail(&device["type"]))
            .serial(device_id)
            .notes(&label)
            .extra(DeviceRecordExtra {
                nmos: Some(DeviceRecordExtraNmos {
                    node_id: text(&node["id"]),
                    senders: sends,
                    receivers: hears,
                }),
                ..DeviceRecordExtra::default()
            });
        out.push((prefix, sighting));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// nodes, devices, senders, receivers, flows.
    type Registry = (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>);

    fn bench() -> Registry {
        let nodes = vec![json!({"id": "n1", "label": "WBS-32me", "api": {"endpoints": [{"host": "44.44.44.150", "port": 3212}]}})];
        let devices = vec![json!({"id": "d1", "node_id": "n1", "label": "Stage Left", "type": "urn:x-nmos:device:generic"})];
        let flows = vec![json!({"id": "f1", "format": "urn:x-nmos:format:audio"})];
        let senders = vec![
            json!({"id": "s1", "device_id": "d1", "label": "Mic 1", "flow_id": "f1", "transport": "urn:x-nmos:transport:rtp.mcast"}),
            json!({"id": "s9", "device_id": "other", "label": "Not mine"}),
        ];
        let receivers = vec![json!({"id": "r1", "device_id": "d1", "label": "Monitor", "format": "urn:x-nmos:format:audio",
            "transport": "urn:x-nmos:transport:rtp", "subscription": {"sender_id": "s7", "active": true}})];
        (nodes, devices, senders, receivers, flows)
    }

    #[test]
    fn a_device_is_said_with_its_own_senders_and_receivers() {
        let (n, d, s, r, f) = bench();
        let out = sightings_from(&n, &d, &s, &r, &f);
        assert_eq!(out.len(), 1);
        let (prefix, sighting) = &out[0];
        assert!(prefix.ends_with("/nmos/Device/d1"), "{prefix}");
        assert_eq!(sighting.device_id(), "nmos_device:d1", "identity is the IS-04 id, never the address");
        let rec = sighting.record(0).unwrap();
        let nmos = rec.extra.unwrap().nmos.unwrap();
        assert_eq!(nmos.node_id.as_deref(), Some("n1"));
        assert_eq!(nmos.senders.len(), 1, "another device's sender is not this one's");
        assert_eq!(nmos.senders[0].label, "Mic 1");
        assert_eq!(nmos.senders[0].format.as_deref(), Some("urn:x-nmos:format:audio"), "the format comes off the flow");
        assert_eq!(nmos.receivers[0].subscribed_sender.as_deref(), Some("s7"));
        assert_eq!(rec.notes.as_deref(), Some("Stage Left"));
    }

    #[test]
    fn a_device_whose_node_was_not_read_is_not_said() {
        let (_, d, s, r, f) = bench();
        assert!(sightings_from(&[], &d, &s, &r, &f).is_empty());
    }

    /// Grouped by device, each Device keeps ITS endpoints in registry order,
    /// however the registry interleaves them across Devices.
    #[test]
    fn interleaved_endpoints_land_on_their_own_device_in_registry_order() {
        let (n, mut d, _, _, f) = bench();
        d.push(json!({"id": "d2", "node_id": "n1", "label": "Stage Right"}));
        let senders = vec![
            json!({"id": "a", "device_id": "d1"}),
            json!({"id": "b", "device_id": "d2"}),
            json!({"id": "c", "device_id": "d1"}),
            json!({"id": "e", "device_id": "d2"}),
        ];
        let receivers = vec![json!({"id": "x", "device_id": "d2"})];
        let out = sightings_from(&n, &d, &senders, &receivers, &f);
        let ids = |i: usize| {
            let nmos = out[i].1.record(0).unwrap().extra.unwrap().nmos.unwrap();
            let s: Vec<String> = nmos.senders.into_iter().map(|s| s.id).collect();
            let r: Vec<String> = nmos.receivers.into_iter().map(|r| r.id).collect();
            (s, r)
        };
        assert_eq!(ids(0), (vec!["a".to_string(), "c".to_string()], vec![]));
        assert_eq!(ids(1), (vec!["b".to_string(), "e".to_string()], vec!["x".to_string()]));
    }

    #[test]
    fn a_sender_whose_flow_was_not_read_carries_no_format() {
        let (n, d, s, r, _) = bench();
        let out = sightings_from(&n, &d, &s, &r, &[]);
        let nmos = out[0].1.record(0).unwrap().extra.unwrap().nmos.unwrap();
        assert_eq!(nmos.senders[0].format, None);
    }
}
