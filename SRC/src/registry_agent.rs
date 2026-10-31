// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The registry, read back onto the DataBus — one row per registered Device.
//!
//! # What this owns, and why it is not in `apkaudio-nmos`
//!
//! `apkaudio-nmos` browses mDNS and publishes one row per NMOS **API** it hears
//! announced: "there is a Node API on this host at this port". That is a
//! finding about the network, and its module header is a contract saying the
//! crate calls none of the APIs it finds.
//!
//! This publishes the other half of the same finding: what is registered
//! INSIDE IS-04. `POD.protocols/PROTOCOL.discovery.NMOS/SRC/bridge/` turns every element the
//! DataBus carries traffic about into a Device with a Sender and a Receiver and
//! POSTs it to the Registration API; until this agent existed, nothing read
//! that back, so the bench's own device catalogue was visible only to a
//! controller on the NMOS network and never on the panel that names it.
//!
//! Both kinds of row go to the same `System/Protocols/nmos/Device/…` tree and
//! therefore into the same table, on purpose: the API and the things on it are
//! one finding at two depths, and `role` says which is which — `Node`, `Query`
//! and `Registration` come off mDNS, `Device` comes from here.
//!
//! # What it must not do
//!
//! * **It must not register or route anything.** `connection.rs` is the write
//!   surface and it is not reached from here. This agent GETs and publishes.
//! * **It must not invent a count.** A Query API response is a PAGE — see
//!   `query::list`, which is the only reader used here for exactly that reason.
//!   `senders` and `receivers` are counts a person will act on; reading page one
//!   of six and publishing `10` is the failure mode this crate was carved out
//!   of, one layer further along.
//! * **It must not publish a device whose node it did not see.** The `host`,
//!   `port` and `addresses` on a row are the NODE's API endpoint, because a
//!   Device in IS-04 has no address of its own. A device whose node is missing
//!   from the same read is a registry mid-write, and it is skipped rather than
//!   given a blank address that reads as unreachable.
//!
//! # Polling, and why that word is used
//!
//! IS-04 has a Query WebSocket and this does not use it (PLAN-319.01 step 4),
//! so this is a poller. `POLL_SECONDS` is the whole latency of the table. It is
//! deliberately slower than the registry's own 12-second registration expiry:
//! polling faster than the thing being observed changes buys nothing but load.

use crate::query::QueryClient;
use apkaudio_contracts::presence;
use apkaudio_contracts::topics::sanitize_segment;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

/// How often the registry is re-read. See the header.
const POLL_SECONDS: u64 = 15;

/// How long rows read from a registry stay on the bus once it stops answering.
///
/// Unreachable is dead: the rows are retained, so without this a registry that
/// went away left its last Devices on the panel for ever, reading as online.
/// Nothing unverified for five minutes is trusted (the bench's trust TTL), and
/// a single missed poll is not a departure, so the grace is that TTL.
const UNANSWERED_CLEAR_SECS: u64 = 300;

/// Whether a registry silent for `silent_for` has had its rows outlive their trust.
pub(crate) fn rows_outlived(silent_for: Duration) -> bool {
    silent_for >= Duration::from_secs(UNANSWERED_CLEAR_SECS)
}

/// The columns a registry row fills in, in the order `families.json` lists them.
///
/// `role` is the constant `"Device"` and that is load-bearing: it is the only
/// field distinguishing these rows from the mDNS ones in the same table.
const DEVICE_KEYS: [&str; 12] = [
    "service",
    "role",
    "senders",
    "receivers",
    "vendor",
    "api_versions",
    "api_proto",
    "api_auth",
    "host",
    "port",
    "addresses",
    // `-1` while the registry holds it — see `apkaudio_contracts::presence`.
    "last_online",
    // `online_since` is appended by the publisher rather than listed here,
    // because it is presence bookkeeping and not a column anyone reads.
];

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Where the Query API is.
///
/// PRECEDENCE, as `apkaudio_nmos::unicast`'s header states it: a registry this
/// process was TOLD about always wins, and discovery is a fallback, never an
/// override.
///
///   1. `APK_NMOS_QUERY_URL`;
///   2. `APK_NMOS_REGISTRY_HOST` (+ `APK_NMOS_QUERY_PORT`, default 3211);
///   3. unicast DNS-SD — [`discover_query_base`];
///   4. `http://127.0.0.1:3211`, the bench registry's Query port.
pub fn query_base() -> String {
    query_base_with(discover_query_base)
}

/// [`query_base`] with the discovery step passed in, so the precedence is
/// testable without a resolver.
pub fn query_base_with(discover: impl FnOnce() -> Option<String>) -> String {
    // SET-BUT-EMPTY IS UNSET: compose passes `${APK_NMOS_REGISTRY_HOST:-}`, so
    // a node that names no registry must still reach discovery.
    let named = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
    if let Some(url) = named("APK_NMOS_QUERY_URL") {
        return url;
    }
    let port = named("APK_NMOS_QUERY_PORT").unwrap_or_else(|| "3211".to_string());
    if let Some(host) = named("APK_NMOS_REGISTRY_HOST") {
        return format!("http://{host}:{port}");
    }
    if let Some(found) = discover() {
        return found;
    }
    format!("http://127.0.0.1:{port}")
}

/// Find a Query API by unicast DNS-SD (PLAN-975.01) — what AMWA `IS-04-04
/// test_01` grades a controller on.
///
/// `APK_NMOS_DNS_SERVER` (`host:port`) with `APK_NMOS_DNS_DOMAIN` asks ONE
/// resolver about ONE domain — the suite's shape: its DNS server sits on
/// `PORT_BASE + 100` and serves `testsuite.nmos.tv`, which no resolv.conf names.
/// Otherwise every search domain in `/etc/resolv.conf` is browsed against every
/// nameserver there. The registry is chosen by BCP-002-01's rule
/// (`select_registry`: lowest `pri`, `pri >= 100` never), and the answer is the
/// scheme and authority only, which is what [`crate::query::QueryClient`] wants.
pub fn discover_query_base() -> Option<String> {
    use apkaudio_nmos::unicast::{
        browse, browse_host_domains, host_resolvers, query_api_url, select_registry, Resolver,
        QUERY_SERVICE,
    };
    let timeout = Duration::from_secs(2);
    let set = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
    let named = set("APK_NMOS_DNS_SERVER").zip(set("APK_NMOS_DNS_DOMAIN"));
    let found = match named {
        Some((server, domain)) => {
            let server = match server.parse() {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("   ⚠️  [NMOS-REGISTRY] APK_NMOS_DNS_SERVER={server} is not host:port — {e}");
                    return None;
                }
            };
            match browse(&Resolver { server, timeout }, QUERY_SERVICE, &domain) {
                Ok(found) => found,
                Err(e) => {
                    eprintln!("   ⚠️  [NMOS-REGISTRY] unicast DNS-SD in {domain}: {e}");
                    return None;
                }
            }
        }
        None => browse_host_domains(QUERY_SERVICE, &host_resolvers(), timeout)
            .into_iter()
            .map(|(_, instance)| instance)
            .collect(),
    };
    let chosen = select_registry(&found)?;
    let base = crate::facade::query_api_url_in(&query_api_url(chosen))?;
    println!("   🔎 [NMOS-REGISTRY] found {base} by unicast DNS-SD ({})", chosen.name);
    Some(base)
}

/// One registered Device, flattened into the fields a discovery row carries.
struct Row {
    /// The retained topic prefix this row's fields hang under.
    prefix: String,
    fields: BTreeMap<&'static str, String>,
}

/// Turn one read of the registry into the rows to publish.
///
/// Split from the publishing loop so it can be tested against captured registry
/// JSON without a broker or a network.
pub(crate) fn rows_from(
    nodes: &[Value],
    devices: &[Value],
    senders: &[Value],
    receivers: &[Value],
) -> Vec<(String, BTreeMap<&'static str, String>)> {
    let by_id: HashMap<&str, &Value> =
        nodes.iter().filter_map(|n| Some((n["id"].as_str()?, n))).collect();

    let mut sender_count: HashMap<&str, usize> = HashMap::new();
    for s in senders {
        if let Some(id) = s["device_id"].as_str() {
            *sender_count.entry(id).or_default() += 1;
        }
    }
    let mut receiver_count: HashMap<&str, usize> = HashMap::new();
    for r in receivers {
        if let Some(id) = r["device_id"].as_str() {
            *receiver_count.entry(id).or_default() += 1;
        }
    }

    let mut out = Vec::new();
    for device in devices {
        let Some(device_id) = device["id"].as_str() else { continue };
        let Some(node) = device["node_id"].as_str().and_then(|n| by_id.get(n)) else {
            // A device whose node is not in the same read — see the header.
            continue;
        };
        let endpoint = &node["api"]["endpoints"][0];
        let host = endpoint["host"].as_str().unwrap_or_default().to_string();
        let port = endpoint["port"].as_u64().map(|p| p.to_string()).unwrap_or_default();
        if host.is_empty() || port.is_empty() {
            continue;
        }

        let versions = node["api"]["versions"]
            .as_array()
            .map(|v| v.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default();

        let mut fields = BTreeMap::new();
        fields.insert("service", device["label"].as_str().unwrap_or(device_id).to_string());
        fields.insert("role", "Device".to_string());
        fields.insert("senders", sender_count.get(device_id).copied().unwrap_or(0).to_string());
        fields.insert("receivers", receiver_count.get(device_id).copied().unwrap_or(0).to_string());
        // Not a MAC lookup, and not a guess. Every other row in this table gets
        // `vendor` from the IEEE block its address falls in; a registered Device
        // has no NIC of its own to look up, so the only true answer to "whose is
        // this" is the node that registered it. `APK:audio:DataBus` in that
        // column is the bench saying which of its own elements this row is.
        fields.insert("vendor", node["label"].as_str().unwrap_or("-").to_string());
        fields.insert("api_versions", if versions.is_empty() { "-".into() } else { versions });
        fields.insert(
            "api_proto",
            endpoint["protocol"].as_str().unwrap_or("-").to_string(),
        );
        // `authorization` is absent on most endpoints, and absent is `?` rather
        // than `NONE` — the same distinction `apkaudio_nmos::auth_label` makes,
        // for the same reason: absence is not a security claim.
        fields.insert(
            "api_auth",
            match endpoint["authorization"].as_bool() {
                Some(true) => "required".to_string(),
                Some(false) => "NONE".to_string(),
                None => "?".to_string(),
            },
        );
        fields.insert("host", host.clone());
        fields.insert("port", port.clone());
        fields.insert("addresses", host.clone());
        fields.insert("last_online", presence::ONLINE_NOW.to_string());

        // Keyed by node endpoint AND device, so two devices on one node are two
        // rows and the same device across a restart is the same row. The device
        // id is a v5 UUID derived from the element key, so it is stable.
        let prefix = format!(
            "APK.audio/System/Protocols/nmos/Device/{}_{}_{}",
            sanitize_segment(&host),
            port,
            sanitize_segment(device_id),
        );
        out.push((prefix, fields));
    }
    out
}

/// Read the registry forever, publishing what it holds.
///
/// Never returns. A registry that is not answering is not an error here — the
/// bench runs without one — so a failed read logs once per transition and the
/// loop goes on, rather than exiting a thread the orchestrator cannot restart.
/// The bus token, the `[section]` in `config.ini` and the runner's `token =`.
const TOKEN: &str = "nmos-control";

/// The crate's `config.ini` as compiled in — the same text the runner publishes
/// retained at `<topic>/config`, so the key it shows is the key obeyed here.
const CONFIG_INI: &str = include_str!("../config.ini");

/// `enabled` from the `[nmos-control]` section (LOOSE-nmos-control-config).
///
/// THE KEY IS OBEYED, NOT DECORATIVE. It said `false` while the container ran
/// the agent anyway, because nothing read it. Owner decision 2026-10-30: honour
/// it, and ship `true`. Missing key or section reads as enabled — a container
/// started on purpose is wanted unless its config says otherwise — and any
/// value but `true`/`yes`/`on`/`1` (any case) reads as disabled, so a typo
/// errs towards idling where the bus says why, not towards polling unseen.
pub fn enabled_in(ini: &str) -> bool {
    let mut in_section = false;
    for raw in ini.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim().eq_ignore_ascii_case(TOKEN);
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "enabled" {
                return matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1");
            }
        }
    }
    true
}

/// The config this process runs with: `APK_PLUGIN_CONFIG` when it names a file
/// that reads (the runner's own override, so both halves read one file), else
/// the compiled-in `config.ini`.
fn configured_ini() -> String {
    std::env::var("APK_PLUGIN_CONFIG")
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_else(|| CONFIG_INI.to_string())
}

/// Say on the bus, retained, what this agent is doing: `incoming/state` with a
/// word from `agent_state::AGENT_STATES` and `incoming/detail` with one line.
/// Restated on every (re)connect, because a broker that lost its retained
/// store lost these too, and because the last will leaves `unavailable` there
/// for the next process to overwrite.
fn say_state(client: &rumqttc::Client, state: &str, detail: &str) {
    for (leaf, payload) in [("state", state), ("detail", detail)] {
        if let Ok((topic, retain)) = apkaudio_contracts::baremetal_io::module_incoming(TOKEN, leaf) {
            let _ = client.try_publish(topic, rumqttc::QoS::AtLeastOnce, retain, payload.to_string());
        }
    }
}

pub fn run_registry_agent(mqtt_host: &str, mqtt_port: u16) {
    let enabled = enabled_in(&configured_ini());
    let base = if enabled { query_base() } else { String::new() };
    let mut options = rumqttc::MqttOptions::new(
        format!("apkaudio-nmos-registry-{}", std::process::id()),
        mqtt_host,
        mqtt_port,
    );
    options.set_keep_alive(Duration::from_secs(30));
    if let Some((username, password)) = apkaudio_contracts::broker_auth::credentials() {
        options.set_credentials(username, password);
    }
    let (client, mut connection) = rumqttc::Client::new(options, 32);
    let (state, detail) = if enabled {
        ("listening", format!("reading the IS-04 Query API at {base} every {POLL_SECONDS}s"))
    } else {
        (
            "unavailable",
            "idle: enabled = false in config.ini [nmos-control]; no registry is read and no Device row is published"
                .to_string(),
        )
    };
    {
        let client = client.clone();
        std::thread::spawn(move || {
            apkaudio_contracts::broker_backoff::drain(
                "nmos-registry",
                connection.iter(),
                |e| matches!(e, rumqttc::ConnectionError::ConnectionRefused(_)),
                |event| {
                    if matches!(event, rumqttc::Event::Incoming(rumqttc::Packet::ConnAck(_))) {
                        say_state(&client, state, &detail);
                    }
                },
            );
        });
    }

    // DISABLED IDLES, IT DOES NOT RETURN: the runner reads a returned agent as
    // a failed hunter and exits 70, and the restart policy would loop it. No
    // `tick()` either, so the stall watchdog is never armed for an idle agent.
    if !enabled {
        println!("💤 [NMOS-REGISTRY] enabled = false in config.ini — idle; reading no registry");
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }

    let query = QueryClient::new(&base);
    println!("🚀 [NMOS-REGISTRY] reading IS-04 at {base} every {POLL_SECONDS}s");

    // What was last published per topic. A registry that has not changed since
    // Tuesday must not narrate itself once every fifteen seconds — the same
    // rule `apkaudio-nmos` keeps, and the reason both presence fields are
    // constants rather than timestamps.
    let mut published: HashMap<String, String> = HashMap::new();
    let mut arrived = presence::Presence::new();
    let mut standing: HashSet<String> = HashSet::new();
    let mut reachable: Option<bool> = None;
    // When the registry last answered — what the rows on the bus are verified by.
    let mut last_answer = std::time::Instant::now();

    loop {
        match read_all(&query) {
            Ok((nodes, devices, senders, receivers)) => {
                last_answer = std::time::Instant::now();
                if reachable != Some(true) {
                    println!(
                        "   ✅ [NMOS-REGISTRY] {} node(s), {} device(s), {} sender(s), {} receiver(s)",
                        nodes.len(),
                        devices.len(),
                        senders.len(),
                        receivers.len(),
                    );
                    reachable = Some(true);
                }
                let rows: Vec<Row> = rows_from(&nodes, &devices, &senders, &receivers)
                    .into_iter()
                    .map(|(prefix, fields)| Row { prefix, fields })
                    .collect();
                let seen: HashSet<String> = rows.iter().map(|r| r.prefix.clone()).collect();

                for row in &rows {
                    // NO PRESENCE HERE, and not by omission (PLAN-3318.01). The
                    // Devices in this registry are what `PROTOCOL.discovery.NMOS/SRC/
                    // bridge` registered for every retained
                    // `APK.audio/Discovery/+/+` document — so saying them back
                    // onto `Discovery/` registers a new Device for each, which
                    // this reads, which says another. Measured 2026-09-17: 325
                    // documents and a registry growing ~100 Devices a minute
                    // within three minutes of deploying it. These rows are the
                    // bench describing itself, not a sighting.
                    let since = arrived.since(&row.prefix, now_secs()).to_string();
                    for key in DEVICE_KEYS {
                        let Some(value) = row.fields.get(key) else { continue };
                        publish_if_changed(
                            &client,
                            &mut published,
                            &format!("{}/{}", row.prefix, key),
                            value,
                        );
                    }
                    publish_if_changed(
                        &client,
                        &mut published,
                        &format!("{}/{}", row.prefix, presence::ONLINE_SINCE_KEY),
                        &since,
                    );
                }

                // A device that left the registry leaves the table with it. The
                // whole subtree is cleared rather than stamped offline, which is
                // what every other hunter does — a row that stays behind is a
                // device the panel says is there.
                for gone in standing.difference(&seen) {
                    clear_row(&client, &mut published, &mut arrived, gone);
                    println!("   🗑️  [NMOS-REGISTRY] {gone} left the registry");
                }
                standing = seen;
            }
            Err(e) => {
                if reachable != Some(false) {
                    println!("   ⚠️  [NMOS-REGISTRY] {base} not answering — {e}");
                    reachable = Some(false);
                }
                // Unreachable is dead. The rows are retained; left alone they
                // would say these Devices are online for as long as the broker
                // runs. Past the trust TTL they are cleared like a departure.
                if !standing.is_empty() && rows_outlived(last_answer.elapsed()) {
                    for gone in &standing {
                        clear_row(&client, &mut published, &mut arrived, gone);
                    }
                    println!(
                        "   🗑️  [NMOS-REGISTRY] {base} silent {UNANSWERED_CLEAR_SECS}s — cleared {} row(s)",
                        standing.len()
                    );
                    standing.clear();
                }
            }
        }
        std::thread::sleep(Duration::from_secs(POLL_SECONDS));
    }
}

/// Clear one row's whole retained subtree and forget it was ever said.
fn clear_row(
    client: &rumqttc::Client,
    published: &mut HashMap<String, String>,
    arrived: &mut presence::Presence,
    prefix: &str,
) {
    for key in DEVICE_KEYS.iter().chain([presence::ONLINE_SINCE_KEY].iter()) {
        let topic = format!("{prefix}/{key}");
        published.remove(&topic);
        let _ = client.publish(topic, rumqttc::QoS::AtLeastOnce, true, Vec::new());
    }
    arrived.forget(prefix);
}

fn publish_if_changed(
    client: &rumqttc::Client,
    published: &mut HashMap<String, String>,
    topic: &str,
    value: &str,
) {
    if published.get(topic).is_some_and(|p| p == value) {
        return;
    }
    published.insert(topic.to_string(), value.to_string());
    let _ = client.publish(
        topic.to_string(),
        rumqttc::QoS::AtLeastOnce,
        true,
        value.as_bytes().to_vec(),
    );
}

type Read = (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>);

/// One consistent-enough read of the four collections a row needs.
///
/// All four or none: a partial read would publish devices with the sender count
/// of whichever collection happened to answer, which is a wrong number rather
/// than a missing one.
fn read_all(query: &QueryClient) -> Result<Read, crate::NmosError> {
    Ok((
        query.list("nodes")?.items,
        query.list("devices")?.items,
        query.list("senders")?.items,
        query.list("receivers")?.items,
    ))
}

#[cfg(test)]
#[path = "registry_agent_tests.rs"]
mod tests;
