# 🔍 Architecture audit — PLUGIN.NMOS_CONTROL (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
The NMOS controller side: IS-04 Query (paged), IS-04 WebSocket subscriptions, IS-05 Connection staging, the AMWA testing façade, and a registry agent that mirrors registered Devices onto the bus. Rust crate `apkaudio-nmos-control`, ~3,500 lines incl. 5 examples, 51 tests. Sampled: `SRC/Cargo.toml`, `SRC/config.ini`, `SRC/src/registry_agent.rs`, `lib.rs`, bin, test-file counts, compose, CI, README.

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| APK.plugin.SDK (`apk-plugin-runner`, `apkaudio-contracts`) | git dep `tag = "sdk-v0.5"` | Conformist (versioned) |
| PLUGIN.NMOS (`apkaudio-nmos`) | git dep pinned `rev = af623bc…` (unicast DNS-SD walk) | Customer–Supplier |
| PLUGIN.NMOS (browse agent) | both write rows under `APK.audio/System/Protocols/nmos/…` (this one `Device/*`, role `Device`) | Shared table (two writers, partitioned by `role`) |
| PROTOCOL.discovery.NMOS registry | HTTP IS-04 Query `127.0.0.1:3211` default, env overrides | Conformist to AMWA spec (adapter: `query.rs`) |
| DISCOVERY.Engine | compose `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml`; shared plugin image + workspace | Customer–Supplier (file-level) |
| Shell NMOS panel | retained `Device/{deviceId}/{key}` | Published Language |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 3 | All code deps versioned (tag / pinned rev); compose/build reach into DISCOVERY.Engine is the recorded house pattern; the shared `nmos` subtree is partitioned by `role` |
| Boundary Integrity | 3 | IS-04/IS-05 each behind its own module with typed errors; the session is the runner's and agent functions take a `RowSink`; rows keyed by the device UUID only |
| Duplication Control | 3 | SDK `sanitize_segment`, `topics::protocols`, runner `Session` (credentials, id, backoff) |
| Testing & Contracts | 2 | 57 tests incl. the row schema and what is published; the shared `nmos` row schema is not yet in `apkaudio-contracts` (handoff filed) |
| Change management | 3 | API versions explicit (Query v1.3, Connection v1.1); deps and CI pinned to `sdk-v0.5`; the re-key carries its own cleanup of the old keys |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. **Good: a deliberate split from the discovery crate.** [`SRC/Cargo.toml`](../../SRC/Cargo.toml) explains why the controller is not in `apkaudio-nmos` (keeping that crate's "never calls the APIs" contract) and depends on it by pinned git rev rather than a path.
2. **Good: protocol adapters per spec.** `query.rs` (paging via `Link: rel="next"`), `connection.rs`, `subscription.rs`, `facade.rs` each own one AMWA surface; `connection.rs` is not reachable from the agent, so the running container only GETs.
3. **Shared mutable table with PLUGIN.NMOS.** Rows go into the same `nmos` table the mDNS browse agent fills, distinguished only by `role = Device`. Each repo now tests its own row (`the_device_row_schema` here, `the_row_is_exactly_the_published_leaves` in PLUGIN.NMOS); the one schema both run is waiting on `apkaudio-contracts` (handoff filed).
4. **Good: unreachable is dead.** `unanswered_clear_s = 300` clears every row a silent registry gave, and the agent does not echo registry Devices back onto `Discovery/` (feedback loop measured 2026-09-17, README).

The other 2026-10-30 findings (IP in the identity, raw broker client, compose coupling, CI `@main`) are delivered or recorded as kept by design — see [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
