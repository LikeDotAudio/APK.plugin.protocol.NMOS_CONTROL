// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apk-nmos-control` — the IS-04 registry agent as its own container. It shared
//! `apk-nmos` with the mDNS browse agent (two modules, one process) until
//! APK:plugin:NMOS_CONTROL became its own stack; the two meet in the bus table,
//! where `role` separates their rows, and nowhere else.

apk_plugin_runner::main!(token = "nmos-control", lib = apkaudio_nmos_control, run = [run_registry_agent]);
