# Principles PLUGIN.NMOS_CONTROL keeps

Each rule is pointed at the code that keeps it; where the code bends one, it says so. Ecosystem
rules live in the root: [A frame may not write to hardware](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.A%20frame%20may%20not%20write%20to%20hardware.md),
[Refusal over fabrication](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Refusal%20over%20fabrication.md),
[Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Doctrine.md).

← [Philosophy](INDEX.md) · [Repo README](../../README.md)

| Principle | Kept by |
|---|---|
| **A Query response is a page.** Nothing reads a collection except through the link-following `list`, so a count is never page one of six. | `QueryClient::list`, [`query.rs:107`](../../SRC/src/query.rs). |
| **Never invent a count.** All four collections read in one pass, or none published. | `read_all`, [`registry_agent.rs:403`](../../SRC/src/registry_agent.rs). |
| **The agent writes nothing to a device.** IS-05 `stage_and_activate` exists, and only the `route_receiver` example reaches it. | [`connection.rs:88`](../../SRC/src/connection.rs); [`registry_agent.rs`](../../SRC/src/registry_agent.rs) header, "What it must not do". |
| **Absence is cleared, not stamped.** A Device that leaves the registry has its whole subtree cleared, and so does every row of a registry silent for 300 s; one whose node is missing is skipped, not given a blank address. | `standing.difference(&seen)` and `rows_outlived` in `run_registry_agent`; `clear_row`; `rows_from`; test `rows_of_a_silent_registry_are_cleared_after_the_trust_ttl`. |
| **Identity is the device id, never an address** (audit 2026-10-30). A row is keyed by the IS-04 device UUID alone; the node's host/port are fields, so a DHCP change or a re-registration through another node is the same row. | `rows_from` in [`registry_agent.rs`](../../SRC/src/registry_agent.rs); test `a_node_address_change_does_not_rekey_the_device`. |
| **Do not feed your own loop.** Registry rows publish no presence: the registry's Devices came from `Discovery/+/+`, and saying them back fed a loop (measured 2026-09-17). | [`registry_agent.rs`](../../SRC/src/registry_agent.rs) header. |
| **A named registry wins; discovery is the fallback.** `APK_NMOS_QUERY_URL`, then `APK_NMOS_REGISTRY_HOST`, then unicast DNS-SD, then `127.0.0.1:3211`; in the facade the pre-test prose wins over discovery. Empty variables count as unset. | `query_base_with`, `registry_agent.rs:101`; `discover_query_base`, `:128`; `LiveNcut::visible`, [`facade.rs:362`](../../SRC/src/facade.rs). |
| **Decline rather than guess.** A facade question it cannot ground in a live Query read posts nothing; a timeout is worse than a pass and better than a guess. | `decide`, [`facade.rs:258`](../../SRC/src/facade.rs); the decline at `:504`. |
| **Blocking and small, with stated limits.** `ureq` and `tungstenite` without a runtime or TLS; `wss://` is refused up front. | [`subscription.rs:63`](../../SRC/src/subscription.rs); `SRC/Cargo.toml`. |

## Where the code bends a rule

* **`enabled` is obeyed, and the container stays up when it is `false`** (owner decision 2026-10-30,
  LOOSE-nmos-control-config). The agent idles rather than returning — the runner reads a returned agent as a
  failure and exits 70 — and says why retained through `AgentReport` (`unavailable` at `Agent/state` + `incoming/state`, with the detail)
  (`enabled_in`, `run_registry_agent`; [`SRC/config.ini`](../../SRC/config.ini) ships `enabled = true`).
* **Unreachable is dead, after a grace.** Rows are *retained* (QoS 1). A registry that stops answering
  keeps its last rows on the bus for up to `unanswered_clear_s` (config.ini, 300 s, the trust TTL) so one missed poll
  is not a departure; then every row is cleared (`Settings::rows_outlived`, `clear_row`).
* **The compose file reaches into DISCOVERY.Engine by relative path (kept by design).**
  `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml` (+ the `plugin-volumes.yml` include) is
  the house plugin pattern: one plugin image, one capability floor, one volume declaration, and the
  engine aggregator `include:`s this file (`.apk.scripts/plugin_standalone.py`). Standalone CI takes
  the same files from the SDK tag.
* **Two repos write the `nmos` table** (kept by design, row schema to be contracted). The API rows
  (PLUGIN.NMOS: `Node`/`Query`/`Registration`/`System`) and these `Device` rows are one finding at two
  depths, partitioned by `role`; this repo's side of the schema is held by `the_device_row_schema`.
