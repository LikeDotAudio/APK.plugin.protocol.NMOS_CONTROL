# PLUGIN.NMOS_CONTROL contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. Paths are under `SRC/`.

## MQTT topics

| Topic | Content | Kept by |
|---|---|---|
| `APK.audio/System/Protocols/nmos/Device/{deviceId}/{key}` | retained, QoS 1, `role` = `Device` | `src/registry_agent.rs:134` |
| `Discovery/nmos_device/{deviceId}` records | senders and receivers in `extra.nmos`, written by the runner | `src/device_records.rs:37` |
| `.../nmos-control/incoming/*`, `Agent/*` | agent state and detail, retained | `src/registry_agent.rs` (`AgentReport`) |

The row keys are `service`, `role`, `senders`, `receivers`, `vendor`, `api_versions`, `api_proto`, `api_auth`, `host`, `port`, `addresses`, `last_online`, plus `online_since`.

A device that goes away has its subtree cleared. After `unanswered_clear_s` without an answer, all rows are cleared.

## AMWA NMOS

| Standard | Use | Kept by |
|---|---|---|
| IS-04 Query API v1.3 | read, follows `Link: rel="next"` | `src/query.rs:16` |
| IS-04 Query subscriptions | WebSocket, `ws://` only | `src/subscription.rs` |
| IS-05 Connection API v1.1 | `PATCH /staged`, then read `/active` | `src/connection.rs:20` |
| BCP-002-01 | registry selection by priority | `apkaudio_nmos::unicast` |
| IS-04-04 Testing Facade | `POST /x-nmos/testquestion/v1.0`, port 5001 | `src/facade.rs:66` |

A question needs `test_type`, `question_id`, `name`, `description`, `question`, `answers` and `answer_uri` (`src/facade.rs:78`).

## Exported functions

`run_registry_agent`, `query_base`, `query_base_with`, `discover_query_base`; `QueryClient` (`query.rs`); `stage`, `active`, `stage_and_activate` (`connection.rs`).

## Conformance file

`SRC/conformance/is0404.baseline.json`: keys `suite`, `expect`. `is0404.py` exits 1 when a recorded `Pass` stops passing. `--set-baseline` writes the file.

## Environment variables

| Name | Meaning |
|---|---|
| `APK_NMOS_QUERY_URL` | full Query API base |
| `APK_NMOS_REGISTRY_HOST`, `APK_NMOS_QUERY_PORT` | registry, port default 3211 |
| `APK_NMOS_DNS_SERVER`, `APK_NMOS_DNS_DOMAIN` | one resolver and one domain for DNS-SD |
| `APK_NMOS_COMPOSE` | compose file of the test rig, for `is0404.py` |

An empty value is the same as unset (`src/registry_agent.rs`, `query_base_with`).

## Configuration keys (`config.ini`, `[nmos-control]`)

`raise` = `compose`, `enabled` (only `true`, `yes`, `on`, `1` enable), `poll_s` = 15, `unanswered_clear_s` = 300, `presence_protocols` = `nmos_device`, `presence_inactive_after_s` = 60.

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. File paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:363` (usage text), `Docker/plugin-base.yml` |
| Config, retained | `APK.audio/System/Protocols/nmos-control/config` (the compiled-in `config.ini` as JSON), `/status` = `online`, `/host` on a broker the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/nmos-control/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/nmos-control/incoming/telemetry`: `uptime_s`, `pid`, `last_tick_age_s`, `image_rev`, `counters` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:409` |
| API description | `APK.audio/System/Protocols/nmos-control/incoming/api` (retained); asked again on `APK.audio/System/Protocols/nmos-control/outgoing/api_get` | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:262`, `wire.rs:152` |
| Self test | `APK.audio/System/Protocols/nmos-control/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in the `incoming/` family | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:159`, `wire.rs:337` |
| Override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:369` |
| Command line | no arguments runs; `--help`, `--version` print and exit; anything else exits 2 | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:355` |
| Disable | `enabled = false` in the module section: the process idles and reports `stub`, "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:446` |
| Health check | `apk-plugin-health` reads the file the tick writes | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8207`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `SRC` `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |

## Examples and conformance command lines

| Command | Arguments and environment | Kept by |
|---|---|---|
| `answer_the_suite` | `[host] [port] [registry base URL]`, default `0.0.0.0` 5001 | `SRC/examples/answer_the_suite.rs:33` |
| `route_receiver` | `<base-url> <receiver-id> [sender-id]` | `SRC/examples/route_receiver.rs:14` |
| `walk_registry` | `[base-url] [per-page]` | `SRC/examples/walk_registry.rs:13` |
| `watch_registry` | `[base-url] [path] [seconds]` | `SRC/examples/watch_registry.rs:21` |
| `publish_registry` | `MQTT_HOST`, `MQTT_PORT` | `SRC/examples/publish_registry.rs:17` |
| `conformance/is0404.py` | `--up`, `--set-baseline`, `--timeout S` | `SRC/conformance/is0404.py:240` |

## Façade image

`Docker/Dockerfile.facade` builds `answer_the_suite` with the context `SRC/`. It needs the BuildKit secret `apk_deps_token` for a private dependency. The container answers on port 5001 inside the `nmos` network and publishes no port.

## Log lines and problem records (shared runner)

| Topic | Direction | Retained | Content | Kept by (engine tree) |
|---|---|---|---|---|
| `APK.audio/System/Log/nmos-control/{level}` | publish | no | contract `LogLine`: every line the runner or `elog!` prints | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:5`, `:273` |
| `APK.audio/System/Problems/nmos-control/{key}` | publish, clear | yes | contract `ProblemRecord`: raised while a fault lasts | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:177`, `:185` |

## Names in the source that are not contracts

The source holds these names. Each one is not a contract, for the reason given.

| Name | File and line | Why |
|---|---|---|
| `APK.audio/System/Protocols/nmos/Device/dev-1` | `SRC/src/registry_agent_tests.rs:44` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/nmos/Device/<id>[/<field>]` |
| `APK.audio/System/Protocols/nmos/Device/nmos-bridge_3218_dev-1` | `SRC/src/registry_agent_tests.rs:45` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/nmos/Device/<id>[/<field>]` |

## Additions from the line-by-line audit

Paths follow the convention at the top of this page.

### Registry agent

| Contract | Detail | Kept at |
|---|---|---|
| Environment | `APK_PLUGIN_CONFIG` overlays the built-in config; compose does not pass `APK_NMOS_QUERY_URL` | `src/registry_agent.rs:471-475`, `Docker/docker-compose.yml` |
| Retired rows | retained rows named `{host}_{port}_{id}` are cleared once | `src/registry_agent.rs:364-365`, `:710-713` |
| Poll | request timeout = `poll_s`; flows are read also | `src/registry_agent.rs:566`, `:607` |
| `extra.nmos` | `{node_id, senders[{id, label, format, transport, flow_id}], receivers[{id, label, format, transport, subscribed_sender}]}` | `src/device_records.rs:95-138` |
| Compose labels | raise `compose`, serves `nmos-control`, profile `discovery` | `Docker/docker-compose.yml` |

### HTTP and WebSocket shapes

| Contract | Detail | Kept at |
|---|---|---|
| Query paging | `?paging.limit=100&paging.since=0:0`, `X-Paging-Limit`, at most 1000 pages; 6 resource types | `src/query.rs:20`, `:56`, `:108-131` |
| Subscriptions | `POST` and `DELETE`; body `max_update_rate_ms` 100, `resource_path`, `params`, `persist` false, `secure` false | `src/subscription.rs:196-208`, `:252` |
| Grain | `{grain{topic, data[{path, pre, post}]}}` | `src/subscription.rs:422-459` |
| IS-05 PATCH | `master_enable`, `activation{mode: activate_immediate}`, `sender_id`, `transport_file{data, type: application/sdp}` | `src/connection.rs:94-106` |
| Testing Facade | test types `action`, `single_choice`, `multi_choice`; `{"clear":"True"}`; answer `POST {question_id, answer_response}` to `answer_uri`; status 202, 400, 404, 405; watch limit 85 s | `src/facade.rs:103-110`, `:171`, `:306`, `:397`, `:520` |
| Conformance driver | `APK_NMOS_COMPOSE`; suite API `http://127.0.0.1:5000` (`/config`, `POST /api`); containers `APK-NMOS-Facade`, `NMOS-Testing` | `conformance/is0404.py:90`, `:109-118` |
| Façade image | entry point on `0.0.0.0` 5001 | `Docker/Dockerfile.facade` |

## Audit coverage

**Read line by line** (23 files): `.gitignore`, `Docker/Dockerfile.facade`, `Docker/docker-compose.yml`, `SRC/.dockerignore`, `SRC/Cargo.toml`, `SRC/agent.toml`, `SRC/config.ini`, `SRC/conformance/is0404.baseline.json`, `SRC/conformance/is0404.py`, `SRC/examples/answer_the_suite.rs`, `SRC/examples/publish_registry.rs`, `SRC/examples/route_receiver.rs`, `SRC/examples/walk_registry.rs`, `SRC/examples/watch_registry.rs`, `SRC/src/bin/apk-nmos-control.rs`, `SRC/src/connection.rs`, `SRC/src/device_records.rs`, `SRC/src/facade.rs`, `SRC/src/lib.rs`, `SRC/src/query.rs`, `SRC/src/registry_agent.rs`, `SRC/src/self_test.rs`, `SRC/src/subscription.rs`.

Limit of that reading: blank lines, comment-only `//` lines, lines that hold only a closing bracket, and inline `#[cfg(test)]` modules were left out. A line was cut at 300 characters.

**Not read:** `.github/workflows/ci.yml`, `SRC/src/connection_tests.rs`, `SRC/src/facade_tests.rs`, `SRC/src/query_tests.rs`, `SRC/src/registry_agent_tests.rs`, `SRC/src/subscription_tests.rs`.

*Part of APK.audio. MIT Licence.*
