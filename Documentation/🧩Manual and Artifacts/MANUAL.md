# PLUGIN.NMOS_CONTROL operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin reads an NMOS IS-04 registry. It shows each registered device on the bus, with its senders and receivers. The same repository holds a controller library for IS-04 and IS-05.

## Before you start

- A registry with a Query API must run.
- The broker must run on the node.
- The node must have the `discovery` role.

CAUTION: The IS-05 functions of the library change a live route. The container only reads.

## Start the plugin

1. Set `APK_NMOS_REGISTRY_HOST` when you know the registry.
2. Start the container:

```sh
COMPOSE_PROFILES=discovery docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/Docker/docker-compose.yml' up -d
```

3. Watch `APK.audio/System/Protocols/nmos/Device/#`.

## Screen description

The plugin has no screen of its own. The rows appear in the NMOS table with role `Device`. The picture shows the recorded conformance floor.

![Recorded IS-04-04 baseline](../%F0%9F%93%B8Shots/conformance-baseline.png)

## Operate

### Choose the registry

The plugin takes the first that applies.

1. `APK_NMOS_QUERY_URL`.
2. `APK_NMOS_REGISTRY_HOST` with `APK_NMOS_QUERY_PORT`.
3. A registry found with unicast DNS-SD.
4. `http://127.0.0.1:3211`.

### Walk a registry by hand

1. Run `cargo run -p apkaudio-nmos-control --example walk_registry -- <url>`.
2. Read the items in each collection.

### Run the conformance gate

1. Run `python3 SRC/conformance/is0404.py --up` when the rig can start.
2. Read the exit status. An exit status of 1 means that a test stopped passing.

### Route a receiver

WARNING: The example `route_receiver` writes to a device. Use it only on a mock node or with approval.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| Rows go away after 5 minutes | The registry does not answer | Check the registry |
| The plugin reads the wrong registry | A variable names another one | Check the variables above |
| `Agent/state` shows that it is idle | `enabled` is not true | Change `config.ini` |
| A route says `NOT ADOPTED` | The receiver accepted the request and did not change | Check the device |

## Limits

- The plugin reads the registry every 15 seconds.
- The WebSocket client uses `ws://` only.
- The fifth conformance test is not graded on this bench.

*Part of APK.audio. MIT Licence.*
