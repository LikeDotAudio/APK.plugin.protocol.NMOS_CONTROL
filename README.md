# APK:plugin:NMOS_CONTROL

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

NMOS — the IS-04 registry agent, one container; and the IS-04 / IS-05 controller library it lives in.

**Wiki:** [Documentation/README.md](Documentation/README.md) — principles, architecture, delivery.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile`, extending `plugin-host` in `DISCOVERY.Engine/Docker/plugin-base.yml` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.protocol.NMOS_CONTROL.git) — crate `apkaudio-nmos-control`, a member of the `DISCOVERY.Engine/SRC` workspace; bin `apk-nmos-control` |
| **Container** | `Plugin-NMOS_CONTROL`, command `apk-nmos-control` (`registry_agent::run_registry_agent` under `apk_plugin_runner::main!`) |
| **Profile** | `discovery` |
| **Network** | host — not for multicast, but so the default Query API `127.0.0.1:3211` is the host's |
| **Talks to** | the broker, and the registry's IS-04 Query API: `APK_NMOS_QUERY_URL`, else `http://$APK_NMOS_REGISTRY_HOST:$APK_NMOS_QUERY_PORT`, else one found by unicast DNS-SD (`APK_NMOS_DNS_SERVER` + `APK_NMOS_DNS_DOMAIN`, else `/etc/resolv.conf`), else `http://127.0.0.1:3211` — the bench registry in `PODS/POD.protocols/PROTOCOL.discovery.NMOS`; and, for that walk only, a DNS resolver |
| **Bus token** | `nmos-control` (its rows go into the `nmos` table) |

## What it does

**The agent** (`src/registry_agent.rs`) reads what is registered *inside*
IS-04 every `poll_s` (15 s) — `nodes`, `devices`, `senders` and `receivers`, all four or
none — and publishes one row per Device into the same table the mDNS browse
agent (`APK:plugin:NMOS`) fills. `role = Device` is what separates these rows
from the browse agent's `Node` / `Query` / `Registration` rows. A Device whose
node is missing from the same read is skipped; a Device that leaves the
registry has its whole subtree cleared. A registry that does not answer is
logged once per transition and the loop goes on; once it has been silent for
`unanswered_clear_s` (300 s) every row it gave is cleared too, because
unreachable is dead. The agent only GETs.

**The library** (`src/lib.rs`, `STATUS = "controller"`):

| Module | What |
|---|---|
| `query.rs` | IS-04 Query API v1.3 client. `list()` follows `Link: rel="next"` — a Query response is a page, and there is no single-page entry point |
| `connection.rs` | IS-05 Connection API v1.1: `stage`, `active`, `stage_and_activate` — the write surface, **not reached from the agent** |
| `subscription.rs` | IS-04 Query WebSocket subscriptions (plain `ws://`; no TLS stack, so `wss://` is out of reach) |
| `facade.rs` | the AMWA Testing Façade (`/x-nmos/testquestion`, port 5001) that `IS-04-04` drives a controller through |

## Topics

```
APK.audio/System/Protocols/nmos/Device/{deviceId}/{key}   ← retained, QoS 1, written on change
  key ∈ service role senders receivers vendor api_versions api_proto api_auth
        host port addresses last_online online_since
```

The key is the IS-04 device id alone (a stable v5 UUID): `host`, `port` and
`addresses` (every endpoint host the node offers) are the **node's** API
endpoint — an IS-04 Device has no address of its own, and an address is never
an identity. Builds before 2026-10-30 keyed rows `{host}_{port}_{deviceId}`;
the agent deletes that retained subtree once per process for every Device it
reads (`forget_legacy`). No presence is published for these rows, on
purpose: the registry's Devices are what the bench's NMOS bridge registered
from `APK.audio/Discovery/+/+`, and saying them back onto `Discovery/` fed a
loop (measured 2026-09-17, `registry_agent.rs`). The runner publishes the
retained config at `APK.audio/System/Protocols/nmos-control/config`, the
`incoming/*` module topics and the self test (`src/self_test.rs`).

## Conformance (AMWA IS-04-04)

`Docker/Dockerfile.facade` builds the controller-under-test image `apkaudio-nmos-facade:local` (the `answer_the_suite` example on 0.0.0.0:5001) from `SRC/` alone, `--locked` against the committed `SRC/Cargo.lock`, the private `apkaudio-nmos` fetched with the BuildKit secret `apk_deps_token`; PROTOCOL.discovery.NMOS's `nmos-facade` service (profile `conformance`) runs it next to the AMWA suite. `python3 SRC/conformance/is0404.py [--up] [--set-baseline]` is the ratchet against `SRC/conformance/is0404.baseline.json`.

## Configuration

The agent reads only the environment above and `MQTT_HOST` / `MQTT_PORT`; an
empty variable counts as unset.
`SRC/config.ini` (`[nmos-control]`) is compiled in and published retained;
its keys are read by `registry_agent::Settings::from_ini`, which names a
missing or malformed one: `poll_s` (15) and `unanswered_clear_s` (300) are the
two intervals, and `enabled` (shipped `true`) is obeyed: `false` keeps the
container up but the agent idles, reads no registry, and says so retained
through `agent_state::AgentReport` (`unavailable` at `Agent/state` and
`incoming/state`, with the detail). A config that does not parse idles the
same way and names the key. The poll loop calls `apk_plugin_runner::tick()`
once per pass, so a wedged read trips the runner's stall watchdog. `APK_PLUGIN_CONFIG`
names a file to use instead, for the runner and the agent alike.

## Build, run, test

```sh
# from PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-nmos-control                     # 57 tests (2026-10-30)
cargo run -p apkaudio-nmos-control --example walk_registry -- http://127.0.0.1:3211
cargo run -p apkaudio-nmos-control --example watch_registry -- http://127.0.0.1:3211 /senders 20
cargo run -p apkaudio-nmos-control --example publish_registry          # the agent alone, by hand
cargo run -p apkaudio-nmos-control --example route_receiver -- http://127.0.0.1:3215 <receiver-id> [sender-id]
cargo run -p apkaudio-nmos-control --example answer_the_suite -- 0.0.0.0 5001

COMPOSE_PROFILES=discovery docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/Docker/docker-compose.yml up -d --build
```

The examples need a registry (or the suite) on the other end; that is why they
are examples, not tests. `route_receiver` writes to a device — point it at the
mock node in `PROTOCOL.discovery.NMOS`. `apk-nmos-control` takes no arguments.

`IS-04-04` against this crate, 2026-09-07 (`src/lib.rs`): test_02 – test_05
Pass, test_01 Disabled (unicast DNS-SD, turned off in the bench's suite config).
Since then the controller can find a registry by unicast DNS-SD
(`registry_agent::discover_query_base`, over `apkaudio_nmos::unicast`); test_01
has not been run against it.

## Philosophy

- **A clean 200 is not the whole answer.** A Query response is a page (10 of
  55 measured); `query::list` follows the links and nothing else reads
  (`src/lib.rs`, `src/query.rs`).
- **Never invent a count.** All four collections or none, so a sender count is
  never from a half-read (`read_all` in `src/registry_agent.rs`).
- **A frame may not write to hardware — the agent writes nothing to a device.**
  `connection.rs` is the write surface and only the `route_receiver` example
  reaches it.
- **Absence is a fact, cleared rather than stamped.** A Device that leaves the
  registry leaves the table (`registry_agent.rs`); one with no node is skipped,
  not given a blank address.
- **Don't feed your own loop.** No presence for registry rows, after measuring
  the feedback (`registry_agent.rs`).
- **Discovery and control stay separate crates**, so each header stays a true
  contract (`Cargo.toml`, `src/lib.rs`): the unicast walk is
  `apkaudio_nmos::unicast`, and this crate only calls it.
- **A named registry wins; discovery is the fallback** (`query_base_with`,
  `LiveNcut::visible`).
- **Examples, not tests, where a rig is needed** — a test that passes silently
  when the rig is down is worse than none (`examples/*.rs`).
- **Blocking and small.** `ureq` and `tungstenite` without a runtime or TLS;
  `wss://` is stated out of scope (`Cargo.toml`, `src/subscription.rs`).

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 2/2 since 2026-10-30 12:51 EDT — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
