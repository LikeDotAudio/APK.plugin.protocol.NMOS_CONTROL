// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apk-nmos-control` — the IS-04 registry agent as its own container. It shared
//! `apk-nmos` with the mDNS browse agent (two modules, one process) until
//! APK:plugin:NMOS_CONTROL became its own stack; the two meet in the bus table,
//! where `role` separates their rows, and nowhere else.
//!
//! `manifest = "agent.toml"` (ROAD-3478): the manifest is compiled in, and the
//! runner serves `GET /status` / `GET /telemetry` on 127.0.0.1:8207 — `running`
//! until the registry first answers a read, `serving` after.

apk_plugin_runner::main!(token = "nmos-control", lib = apkaudio_nmos_control, run = [run_registry_agent], manifest = "agent.toml");
