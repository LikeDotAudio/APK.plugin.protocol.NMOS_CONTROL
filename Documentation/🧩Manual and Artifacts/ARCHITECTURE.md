# PLUGIN.NMOS_CONTROL architecture

Crate `apkaudio-nmos-control` (`SRC/`, a member of the `DISCOVERY.Engine/SRC` workspace): the IS-04
registry agent run as container `Plugin-NMOS_CONTROL`, and the IS-04 / IS-05 controller library it
lives in, including the AMWA Testing Façade.

← [Manual and Artifacts](INDEX.md) · [Repo README](../../README.md)

## Use

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-nmos-control                                        # 48 tests
cargo run -p apkaudio-nmos-control --example walk_registry -- http://127.0.0.1:3211
cargo run -p apkaudio-nmos-control --example answer_the_suite -- 0.0.0.0 5001
COMPOSE_PROFILES=discovery docker compose -f PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/Docker/docker-compose.yml up -d
# point it at the AMWA suite's DNS server instead of a named registry:
APK_NMOS_DNS_SERVER=<suite>:<PORT_BASE+100> APK_NMOS_DNS_DOMAIN=testsuite.nmos.tv apk-nmos-control
```

## Files (`SRC/src/`)

| File | Role |
|---|---|
| `bin/apk-nmos-control.rs` | `apk_plugin_runner::main!(token = "nmos-control", run = [run_registry_agent])` |
| `registry_agent.rs` | `query_base` / `discover_query_base`, `read_all`, `rows_from`, the `poll_s` publish loop (one `tick()` per pass) |
| `query.rs` | IS-04 Query API v1.3 client; `list` follows `Link: rel="next"` |
| `connection.rs` | IS-05 Connection API v1.1 (`stage`, `active`, `stage_and_activate`) — the write surface |
| `subscription.rs` | IS-04 Query WebSocket subscriptions (`ws://` only) |
| `facade.rs` | AMWA Testing Façade server on `FACADE_PORT` 5001 (`/x-nmos/testquestion/v1.0`) |
| `self_test.rs` | module `nmos-control` self test |
| `*_tests.rs` | unit tests beside each module |

`SRC/examples/`: `walk_registry`, `watch_registry`, `publish_registry`, `route_receiver` (writes to a
device), `answer_the_suite`.

## Registry agent flow

1. `query_base()` picks the Query API: `APK_NMOS_QUERY_URL` → `APK_NMOS_REGISTRY_HOST:APK_NMOS_QUERY_PORT`
   → `discover_query_base()` (unicast DNS-SD through `apkaudio_nmos::unicast`: `APK_NMOS_DNS_SERVER` +
   `APK_NMOS_DNS_DOMAIN`, else `/etc/resolv.conf`; BCP-002-01 selection) → `http://127.0.0.1:3211`.
2. Every `poll_s` (15 s) `read_all` reads `nodes`, `devices`, `senders`, `receivers`; `rows_from` builds one row
   per Device whose node is present.
3. Changed fields are published retained under
   `APK.audio/System/Protocols/nmos/Device/{deviceId}/{key}` with `role = Device`
   (the mDNS agent in PLUGIN.NMOS fills the same table with `Node`/`Query`/`Registration` rows).
   The pre-2026-10-30 key `{host}_{port}_{deviceId}` is deleted once per process (`forget_legacy`).
   Publishing goes through the `RowSink` trait (`keep(topic, payload)`, retained QoS 1), implemented
   for the runner `Session`'s client — so no agent function takes a broker client, and the tests
   record exactly what is published.
4. A Device gone from the read has its subtree cleared. A failed read is logged once per transition; after `unanswered_clear_s` (300 s) without an answer every standing row is cleared.

## Façade flow

The suite POSTs a question → `route` answers 202 → `respond`: a Query URL in the prose is used;
otherwise `LiveNcut` discovers one; `visible()` reads every collection; `decide` picks the answer or
declines; the answer is POSTed to the question's `answer_uri`.
