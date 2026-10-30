// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Run the registry agent against a live bench, by hand.
//!
//! The Plugin-NMOS_CONTROL container runs `run_registry_agent` under the runner;
//! this is the same call with nothing else in the process, for the case where
//! the question is "does the NMOS tab fill in" and rebuilding the whole
//! back end to ask it is the slow way round.
//!
//!     cargo run -p apkaudio-nmos-control --example publish_registry
//!     MQTT_HOST=10.0.0.9 cargo run … --example publish_registry
//!
//! It never returns; stop it with Ctrl-C. The rows it publishes are retained,
//! which is the point — they are what the panel reads on the next page load.

fn main() {
    let host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = std::env::var("MQTT_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(1883u16);
    apkaudio_nmos_control::run_registry_agent(&host, port);
}
