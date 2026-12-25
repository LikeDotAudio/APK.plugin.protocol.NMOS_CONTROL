# The character of PLUGIN.NMOS_CONTROL

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares about proof. A status code is not evidence.

## Its voice

"**A 200 does not mean the receiver adopted anything.**" (`src/connection.rs:7`).

"THE KEY IS OBEYED, NOT DECORATIVE." (`src/registry_agent.rs`, `enabled_in`).

"a lane nobody can turn green" (`conformance/is0404.baseline.json`), on a conformance floor set at zero.

## Odd choices, and the scars behind them

- **Read back after each write.** A receiver that files the transport file away untouched answers 200 too (PLAN-315.01).
- **A first test that passed for the wrong reason.** The subscription code read `is_sync` from timestamps, and the fixture was made from the same belief. The fixtures are now recorded grains (`src/subscription_tests.rs`).
- **`enabled = false` once did nothing.** The agent ran anyway. Now a typo reads as disabled and the bus says why.
- **A set-but-empty variable is unset.** Compose passes `${VAR:-}`, and discovery must still run.
- **The gate is the script.** The shell gate runner was deleted on purpose, so the exit status of `is0404.py` is the whole gate.
- **Two tokens, `nmos` and `nmos_device`.** Two hunters on one token would retract the documents of each other.

*Part of APK.audio. MIT Licence.*
