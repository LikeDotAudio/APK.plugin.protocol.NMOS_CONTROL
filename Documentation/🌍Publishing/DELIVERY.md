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

By hand: `cargo test -p apkaudio-nmos-control` (48 tests). The examples need a registry or the AMWA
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

* No CI builds or tests it; the AMWA suite is run by hand.
* A code change reaches the running container only after the plugin image is rebuilt and the stack
  brought up again.
