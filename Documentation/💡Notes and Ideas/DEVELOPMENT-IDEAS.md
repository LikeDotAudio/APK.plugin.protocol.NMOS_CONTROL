# Development ideas in PLUGIN.NMOS_CONTROL

← [Notes and Ideas](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

These are directions that the code and its history show. This page holds no to-do list. Roadmap items live only in the monorepo `roadmap.htm`.

## Registry to console

Each device is also a discovery record with its senders and receivers, so that the SPOG console can build sources and destinations.

## A ratchet, not a promise

The conformance file records what passes today. A new pass raises the floor.

## Subscribe instead of poll

The library has the WebSocket subscription. The container still reads every 15 seconds.

*Part of APK.audio. MIT Licence.*
