# PLUGIN.NMOS_CONTROL delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `apk-nmos-control` is compiled into the shared plugin image `apk-plugins:local`
from the `DISCOVERY.Engine/SRC` workspace; it links `apkaudio-nmos` (PLUGIN.NMOS) by path for the
unicast DNS-SD walk.

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```

## Tested

By hand: `cargo test -p apkaudio-nmos-control` (57 tests). The examples need a registry or the AMWA
suite on the other end and are not tests. Conformance is graded by the AMWA suite in
`PODS/POD.protocols/PROTOCOL.discovery.NMOS` (`IS-04-04`, last run 2026-09-07: test_02–05 Pass,
test_01 not run). The runner answers `outgoing/selftest_run` for module `nmos-control`.

## Shipped

`Docker/docker-compose.yml` extends `plugin-host` (host networking, so `127.0.0.1:3211` is the host's
registry) and is `include:`d into compose project `apk-audio`; `Plugin-NMOS_CONTROL` starts on nodes
whose roles include `discovery`. `APK_NMOS_REGISTRY_HOST`, `APK_NMOS_QUERY_PORT`,
`APK_NMOS_DNS_SERVER` and `APK_NMOS_DNS_DOMAIN` pass through from the environment. DockTor's
`PODS/POD.manager/MANAGER.Docktor/K8/up-stack.sh` rebuilds one stack. Rows land on the broker; no live
URL of its own.

## Not automated

* CI: `.github/workflows/ci.yml` calls the SDK's `plugin-ci.yml@sdk-v0.5`; the AMWA suite is run by hand.
* A code change reaches the running container only after the plugin image is rebuilt and the stack
  brought up again.

## Delivered from the 2026-10-30 audit

Part of the shared plugin image (`apk-plugins:local`, container `Plugin-NMOS_CONTROL`).

- **Device rows keyed by the device UUID only** — `rows_from` (`SRC/src/registry_agent.rs`) keys `…/nmos/Device/{deviceId}`; host/port stay fields and `addresses` is now every endpoint host the node offers (was a copy of `host`). The pre-audit `{host}_{port}_{deviceId}` retained subtree is deleted once per process (`forget_legacy`). Tests `a_registered_device_becomes_one_row_addressed_at_its_node`, `a_node_address_change_does_not_rekey_the_device`.
- **Runner session, no broker client in agent signatures** — the hand-built `MqttOptions("apkaudio-nmos-registry-{pid}")` + credentials + drain is `Session::new("nmos-control", "registry").spawn_drained_with(ConnAck → say_state)` (unique per node and process — pid alone is 1 in every container). `publish_if_changed`, `clear_row`, `forget_legacy` take `&impl RowSink`; `rumqttc` appears only in the `RowSink` impl and `say_state`. Test `rows_are_kept_on_change_and_cleared_whole` records what is published. Standalone build needs the next SDK tag (publishing tags = needs owner).
- **CI pinned** — `ci.yml` → `plugin-ci.yml@sdk-v0.5` (was `@main`).
- **Relative `extends` into DISCOVERY.Engine** — Kept by design: the house plugin pattern (PRINCIPLES.md "Where the code bends a rule"); the copied volume block is now `include: …/plugin-volumes.yml` (`docker compose config` byte-identical before/after).
- **Row schema, this side** — `the_device_row_schema` pins the 12 `DEVICE_KEYS`, `role = Device` and that every leaf parses as the contract's Protocols family. The shared schema in `apkaudio-contracts` is still open (see IMPROVEMENTS).

Verified: `cargo test -p apkaudio-nmos-control` 57 passed; `cargo build --all-targets` clean.
