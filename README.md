# APK:plugin:NMOS_CONTROL

NMOS — the IS-04 registry agent, one container; and the IS-04/IS-05 controller library it lives in.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:plugins:Build` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.protocol.NMOS_CONTROL.git) — `apkaudio-nmos-control`; the container runs bin `apk-nmos-control` (`registry_agent::run_registry_agent`) |
| **Profile** | `discovery` |
| **Talks to** | the broker, and the registry's Query API (`APK_NMOS_REGISTRY_HOST`:`APK_NMOS_QUERY_PORT`, default `127.0.0.1:3211` — the bench registry in `POD:protocols/PROTOCOL:discovery:NMOS`) |

Reads what is registered INSIDE IS-04 and publishes one row per Device into the same `nmos` table the browse agent (`APK:plugin:NMOS`) fills, `role` separating the two. It was the second module of the `apk-nmos` container (PLAN-3316.01); the two share nothing in memory, so it is its own container now. Host networking, not for multicast, but so the Query API default of `127.0.0.1` is the host's. Bus token `nmos-control`. `connection.rs` (IS-05) is the write surface and is not reached from the agent.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
