# PLUGIN.NMOS_CONTROL delivery

← [Publishing](INDEX.md) · [Repo README](../../README.md)

## Built

No Dockerfile here. `apk-nmos-control` is compiled into the shared plugin image `apk-plugins:local`
from the `DISCOVERY.Engine/SRC` workspace; it links `apkaudio-nmos` (PLUGIN.NMOS) by path for the
unicast DNS-SD walk.

```sh
docker build -f PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile --target plugins -t apk-plugins:local .
```

`Docker/Dockerfile.facade` builds the IS-04-04 controller under test, `apkaudio-nmos-facade:local`,
from this repository's `SRC/` alone (LOOSE-nmos-facade-standalone): the committed `SRC/Cargo.lock`,
`--locked`, the private `apkaudio-nmos` (APK.plugin.protocol.NMOS, by rev) fetched inside the build
with the BuildKit secret `apk_deps_token` (never a build arg; PLUGIN.SQL's pattern).
PROTOCOL.discovery.NMOS's `nmos-facade` service builds it with that secret:

```sh
APK_DEPS_TOKEN=$(gh auth token) docker compose -f PODS/POD.protocols/PROTOCOL.discovery.NMOS/Docker/docker-compose.yml --profile conformance build nmos-facade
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

* CI: `.github/workflows/ci.yml` calls the SDK's `plugin-ci.yml@sdk-v0.9`; the AMWA suite is run by hand.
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

### Final round (2026-10-30)

- **Shared `nmos` row schema adopted** (was IMPROVEMENTS #1, waiting on contracts — delivered by contracts 7763d73b6) — row prefixes are `apkaudio_contracts::nmos_rows::device_prefix`; `the_device_row_schema` now asserts the columns + `online_since` equal `nmos_rows::DEVICE_KEYS`, `writer_of("Device")` is the Device writer and `row_problems` is empty. PLUGIN.NMOS runs the same schema (`the_row_is_a_contract_nmos_row`). `cargo test -p apkaudio-nmos-control` 57 passed.
- **The IS-04-04 façade image and ratchet live here now** (handoff from PROTOCOL.discovery.NMOS #1) — `Docker/Dockerfile.facade` (image `apkaudio-nmos-facade:local`, entrypoint `answer-the-suite 0.0.0.0 5001`; build context = checkout root then, `SRC/` alone since LOOSE-nmos-facade-standalone below) and `SRC/conformance/is0404.py` + `is0404.baseline.json` (unchanged ratchet; finds the rig's compose — PROTOCOL.discovery.NMOS, which keeps the `nmos-facade` service, network `nmos`, profile `conformance`, container `APK-NMOS-Facade` — from the checkout root or `APK_NMOS_COMPOSE`). Verified: `docker build -f PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/Docker/Dockerfile.facade .` succeeds; `is0404.py --help` runs and resolves the compose and baseline. Not run: the suite itself (needs `docker compose up`, forbidden here). Standalone build from `SRC/` alone no longer waits on the SDK (`sdk-v0.7` carries `session`); it waits on the private sibling `apkaudio-nmos` (APK.plugin.protocol.NMOS) being fetchable inside `docker build` (APK_DEPS_TOKEN) and on a committed `SRC/Cargo.lock` (re-checked 2026-10-31, LOOSE-sdk-v07-adoptions).
- **SDK tag `sdk-v0.7`** (a023dbd → ec0a92f) — `SRC/Cargo.toml` (runner and contracts) and `.github/workflows/ci.yml` (`plugin-ci.yml@sdk-v0.7`). v0.7 carries the runner's `session`, `unkept` and `docker/plugin-volumes.yml`, so the standalone build the items above waited on now works. Verified 2026-10-31: `git archive HEAD`, extracted alone, `cd SRC && cargo test` 57 passed.
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`; PLUGIN.NMOS at `3508744` (each released on `sdk-v0.9`). Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC` — 57 pass; one `apkaudio-contracts` in the lock.

### Standalone façade (2026-10-31, LOOSE-nmos-facade-standalone)

- `Docker/Dockerfile.facade` builds from `SRC/` alone — no checkout-root context, no copy of the
  engine workspace's eight trees. `apkaudio-nmos` is fetched with the BuildKit secret
  `apk_deps_token` (`RUN --mount=type=secret`, `git … insteadOf` removed again in the same layer).
- `SRC/Cargo.lock` is committed (un-ignored in `.gitignore`), generated in a `git archive HEAD:SRC`
  copy against GitHub: one `apkaudio-contracts` (sdk-v0.9, 132cdae), `apkaudio-nmos` at 3508744.
  `SRC/.dockerignore` keeps `target/` and the generated `.cargo/` out of the context.
- PROTOCOL.discovery.NMOS's compose: context `PLUGIN.NMOS_CONTROL/SRC`, `secrets: [apk_deps_token]`;
  the root `.apk.scripts/cross_copies.allow` rows for the old COPY sources are gone.
- Verified: `docker compose --profile conformance build nmos-facade` with the secret — Compiling
  apkaudio-nmos (rev 3508744) and apkaudio-nmos-control, `--locked`, image built; the token in no
  layer (`docker history --no-trunc`) and no build log line. This host has no buildx plugin, so a
  plain `DOCKER_BUILDKIT=1 docker build --secret …` refuses to run here; compose drives BuildKit itself.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- pin sdk-v2.4 and the providers re-released on it (ROAD-3731: contracts 2.4.0 published) (`f1cc95c`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (8 lines) so they reach System/Log/<token>/<level> (`b1e880a`)
- Cargo.lock: refresh after local build (sdk-v2.4) (`ed1b00f`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
