#!/usr/bin/env python3
# Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
# MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
"""AMWA `IS-04-04`, the Controller suite, run against this repository's controller.

    python3 'PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/SRC/conformance/is0404.py'
    python3 'PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/SRC/conformance/is0404.py' --up
    python3 'PODS/POD.THICK/PLUGINS/PLUGIN.NMOS_CONTROL/SRC/conformance/is0404.py' --set-baseline

OWNED BY PLUGIN.NMOS_CONTROL since the 2026-10-30 audit: the controller, its
façade image (`Docker/Dockerfile.facade` here) and this ratchet are one thing.
The RIG it drives is still PROTOCOL.discovery.NMOS's stack (the AMWA suite
`NMOS-Testing` and the `nmos-facade` service that builds this repo's
Dockerfile) — found from the checkout root, or named by APK_NMOS_COMPOSE.

THIS FILE IS THE GATE AND THERE IS NOTHING ABOVE IT. It was written to be driven
by a lane in the shell gate runner that this repository used to carry; that
runner was deleted on purpose in `2240c51e5` and is not coming back. So the
ratchet below -- baseline in, exit 1 on a `Pass` that stopped passing -- is the
whole of what PLAN-974.01 step 4 asked for, and this script's own exit status is
what any runner reads.

WHAT THIS OWNS: the four things that had to be known to run this suite and were
written down in no file. PLAN-319.01 took its first `IS-04-04` number by hand,
three times, and PLAN-974.01 was carved because none of the arrangement behind
it was committed.

1. THE DEVICE UNDER TEST IS A CONTROLLER, NOT AN API. `IS-04-01` grades
   `nmos-registry` by calling it. This suite stands up its OWN mock registry and
   mock node for the run — on `PORT_BASE + 100 + 2`, nothing to do with the five
   services in docker-compose.yml — and grades a controller by POSTing questions
   at its Testing Façade. So the thing being measured has to be somewhere the
   suite can reach, and that is `nmos-facade` in the `nmos` network. See
   `Dockerfile.facade` for why that beats the host: bridge -> host is dropped by
   this bench's firewall, measured at curl exit 28.

2. THE ARGUMENT SHAPE, WHICH IS TWO ENDPOINTS AND ONLY THE FIRST IS REAL. The
   first is the façade; the second is the IS-04 Query API, which this suite
   DISABLES because it built its own. The suite wants both slots filled anyway.

   THE SECOND HOST IS JSON `null`, NOT THE STRING `"null"`, and that distinction
   cost a run. `NMOSTesting.run_tests` takes `host is None` as "no endpoint" and
   skips resolution; anything else goes to `socket.gethostbyname`, so the string
   spelling — which is what the command line has no way to avoid — dies with
   `[Errno -3] Temporary failure in name resolution` before a single test runs.
   That is the argument for driving the REST API here rather than `nmos-test.py`.

3. THE SUITE'S OWN REST API IS THE RUNNER. `POST /api` on the published 5000
   takes the same arguments and hands back structured results, so this file
   never parses console output and never needs `docker exec` to start a run.

4. A FAÇADE THAT ANSWERS NOTHING IS NOT A SLOW RUN. `CONTROLLER_TESTING_TIMEOUT`
   is 120 seconds PER QUESTION, so a dead façade is a quarter of an hour of
   waiting followed by a wall of failures that all say the same thing. The
   preflight below asks the suite container to reach the façade first, and that
   check is the one thing in this file that HARD FAILS.

WHAT IT MUST NOT DO: gate on a conformance verdict it has never seen pass.
PLAN-316.01's ruling is that a ceiling set at zero is a lane nobody can turn
green, so the states are REPORTED and only a `Pass` that stopped passing is a
failure — the ratchet shape the rest of this repository already uses.
`test_01` is `Test Disabled` on this bench for a reason `conf/UserConfig.py`
states and PLAN-975.01 owns; it must never read as a failure here.

THIS SCRIPT DOES NOT EDIT `conf/UserConfig.py`, AND THAT IS A BOUNDARY RATHER
THAN AN OMISSION. Everything above works with DNS-SD off. Turning it on is
PLAN-975.01's decision and it changes what `IS-04-01` sees.
"""

import argparse
import json
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _rig_compose():
    """PROTOCOL.discovery.NMOS's compose file — the rig (suite + façade service).

    APK_NMOS_COMPOSE when set; else found from the checkout root (the first
    parent holding PODS/), because this script moved repositories and the rig
    did not (2026-10-30 audit). A spelled `../../..` would break again on the
    next move, which is how the previous copy of this line broke."""
    import os
    named = os.environ.get("APK_NMOS_COMPOSE", "").strip()
    if named:
        return Path(named)
    for parent in HERE.parents:
        candidate = parent / "PODS" / "POD.protocols" / "PROTOCOL.discovery.NMOS" / "Docker" / "docker-compose.yml"
        if candidate.is_file():
            return candidate
    return Path("PODS/POD.protocols/PROTOCOL.discovery.NMOS/Docker/docker-compose.yml")


COMPOSE = _rig_compose()
BASELINE = HERE / "is0404.baseline.json"

SUITE = "IS-04-04"

# The suite's GUI and REST API as docker-compose.yml publishes it. This script
# runs on the HOST, so it uses the published loopback address and never the
# compose service name -- the same split conf/UserConfig.py carries the other
# half of.
TESTING_API = "http://127.0.0.1:5000"

# The façade, as the SUITE reaches it: a service name on the `nmos` network.
# Nothing publishes this port, deliberately -- see the `nmos-facade` block in
# docker-compose.yml. The container name is what `docker exec` needs and the
# service name is what the suite resolves; both are stated because they differ.
FACADE_SERVICE = "nmos-facade"
FACADE_PORT = 5001
FACADE_CONTAINER = "APK-NMOS-Facade"
TESTING_CONTAINER = "NMOS-Testing"

# Derived from COMPOSE, not spelled: the spelled copy named
# APK:PODS/Server:Discovery:NMOS long after the pod-root rename.
UP = f"docker compose -f '{COMPOSE}' up -d --build"

# Long enough for four tests whose per-question ceiling is 120 s and whose
# `test_05` deliberately waits for a sender to come back -- 12.4 s to 51.0 s
# observed for the whole suite -- and short enough that a run which has gone
# wrong in a way the preflight could not see ends rather than hangs.
RUN_TIMEOUT_S = 900

PASS = "Pass"


class RigError(Exception):
    """A precondition did not hold. The message is what the operator must act on."""


def preflight_suite():
    """The suite's REST API answers. Nothing else in this file can run if not."""
    try:
        with urllib.request.urlopen(TESTING_API + "/config", timeout=10) as r:
            r.read()
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        raise RigError(f"the AMWA suite did not answer {TESTING_API}/config: {e}\n"
                       f"   {UP}") from e


def preflight_facade():
    """The façade answers THE SUITE. Asked from inside the suite's container,
    because that is the only vantage point where the answer means anything: the
    façade's port is not published, and the host cannot stand in for a peer on
    the bridge network -- the reverse leg is firewalled, which is the whole
    reason the façade is a container at all.

    A 405 IS A PASS HERE. `facade::route` answers 405 to anything that is not
    the POST the suite makes, so what a GET proves is that something accepted
    the connection and routed it. Curl's exit code, not the status, is the
    signal -- 7 for a refused connection, 28 for a timeout, 0 for an answer."""
    probe = ["docker", "exec", TESTING_CONTAINER, "curl", "--silent",
             "--max-time", "8", "--output", "/dev/null",
             "--write-out", "%{http_code}",
             f"http://{FACADE_SERVICE}:{FACADE_PORT}/"]
    try:
        done = subprocess.run(probe, capture_output=True, text=True, timeout=30)
    except FileNotFoundError as e:
        raise RigError(f"docker is not on this bench, so the façade cannot be "
                       f"reached from the suite's network: {e}") from e
    except subprocess.TimeoutExpired as e:
        raise RigError(f"the façade probe did not return: {e}") from e
    if done.returncode != 0:
        raise RigError(
            f"THE FAÇADE ANSWERED NOTHING AT ALL. `{FACADE_SERVICE}:{FACADE_PORT}` is "
            f"not reachable from {TESTING_CONTAINER} (curl exit {done.returncode}).\n"
            f"   Running the suite against it would spend 120 s per question "
            f"discovering the same thing.\n"
            f"   {UP}\n"
            f"   docker logs {FACADE_CONTAINER}")
    return done.stdout.strip()


def compose_up():
    """`up -d --build`, which is idempotent on a stack already running and is
    also the only way a config edit reaches a container here -- nothing in this
    stack is bind-mounted. Same verb, same reason, as nmos_rig.py --up."""
    print("🐳 [IS-04-04] docker compose up -d --build")
    done = subprocess.run(
        ["docker", "compose", "-f", str(COMPOSE), "up", "-d", "--build"],
        capture_output=True, text=True)
    if done.returncode != 0:
        raise RigError("the stack would not come up:\n" + done.stderr.strip())


def run_suite(timeout):
    """POST the run and return the parsed results. See point 2 in the header for
    why the second host is a JSON null and not the four characters `null`."""
    body = {
        "suite": SUITE,
        # [ the façade , the IS-04 Query API this suite does not use ]
        "host": [FACADE_SERVICE, None],
        "port": [FACADE_PORT, 0],
        "version": ["v1.0", "v1.3"],
        "selection": "all",
        "output": "json",
    }
    req = urllib.request.Request(
        TESTING_API + "/api", data=json.dumps(body).encode(),
        headers={"Content-Type": "application/json"}, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return json.loads(r.read())
    except urllib.error.HTTPError as e:
        # The suite returns its own traceback as the 400 body, and that is the
        # most useful thing it has to say -- flattening it to "400" throws away
        # the line number of the argument it disagreed with.
        raise RigError(f"the suite refused the run ({e.code}):\n"
                       + e.read().decode("utf-8", "replace")[:2000]) from e
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        raise RigError(f"the run did not come back: {e}") from e


# The suite reports its own scaffolding as tests. `__init__`, `set_up_tests` and
# `tear_down_tests` are always `Not Applicable` and are not results.
SCAFFOLD = {"__init__", "set_up_tests", "tear_down_tests"}


def states_of(results):
    return {t["name"]: t["state"] for t in results["results"]
            if t["name"] not in SCAFFOLD}


def load_baseline():
    if not BASELINE.exists():
        # CLAUDE.md section 5: a missing path is a hard failure, never a skip.
        raise RigError(f"the baseline is missing: {BASELINE}\n"
                       f"   python3 '{Path(__file__).name}' --set-baseline")
    return json.loads(BASELINE.read_text(encoding="utf-8"))


def main():
    ap = argparse.ArgumentParser(prog="is0404", description=__doc__.splitlines()[0])
    ap.add_argument("--up", action="store_true",
                    help="bring the stack up first (up -d --build; idempotent)")
    ap.add_argument("--set-baseline", action="store_true",
                    help="record the states this run produced as the new floor")
    ap.add_argument("--timeout", type=float, default=RUN_TIMEOUT_S)
    args = ap.parse_args()

    try:
        if args.up:
            compose_up()
        preflight_suite()
        code = preflight_facade()
        print(f"🎛️  [IS-04-04] {FACADE_SERVICE}:{FACADE_PORT} answered {code} to a GET "
              f"from {TESTING_CONTAINER} — the controller under test is reachable.")

        started = time.time()
        print(f"🧪 [IS-04-04] running the suite (up to {args.timeout:.0f}s)…")
        results = run_suite(args.timeout)
    except RigError as e:
        print(f"❌ [IS-04-04] {e}")
        return 1

    states = states_of(results)
    elapsed = time.time() - started

    print(f"\n{SUITE} — {len(states)} tests in {results.get('duration', elapsed):.1f}s")
    print("-" * 60)
    for t in results["results"]:
        if t["name"] in SCAFFOLD:
            continue
        mark = "✅" if t["state"] == PASS else "➖"
        print(f"  {mark} {t['name']} … {t['state']}")
        detail = (t.get("detail") or "").strip()
        if detail:
            print(f"       {detail[:160]}")
    print("-" * 60)

    if args.set_baseline:
        BASELINE.write_text(json.dumps({
            "_comment": [
                "The floor for is0404.py, which is its own gate.",
                "A Pass that stops passing fails the lane. Anything else is",
                "reported and does not gate -- PLAN-316.01 rules that a",
                "conformance ceiling set at zero is a lane nobody can turn",
                "green, and test_01 is Test Disabled on this bench for the",
                "reason conf/UserConfig.py states. PLAN-975.01 owns changing",
                "that; when it does, this file is raised rather than argued",
                "with.",
                "Written by is0404.py --set-baseline. Do not hand-edit.",
            ],
            "suite": SUITE,
            "expect": states,
        }, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"📌 baseline written: {BASELINE}")
        return 0

    try:
        baseline = load_baseline()
    except RigError as e:
        print(f"❌ [IS-04-04] {e}")
        return 1

    expect = baseline.get("expect", {})
    regressions = []
    for name, was in sorted(expect.items()):
        now = states.get(name)
        if now is None:
            regressions.append(f"{name} did not run at all (was {was})")
        elif was == PASS and now != PASS:
            regressions.append(f"{name} was {was} and is now {now}")

    gained = [n for n, s in sorted(states.items())
              if s == PASS and expect.get(n) != PASS]
    if gained:
        print(f"🎉 newly passing, and the baseline has not been raised: "
              f"{', '.join(gained)}")
        print(f"   python3 '{Path(__file__).name}' --set-baseline")

    if regressions:
        for r in regressions:
            print(f"❌ [IS-04-04] {r}")
        return 1

    passing = sum(1 for s in states.values() if s == PASS)
    print(f"✅ [IS-04-04] {passing} of {len(states)} tests pass, and every one "
          f"that passed before still does.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
