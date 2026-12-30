#!/usr/bin/env -S python3 -B
"""Run a case's probe checks against one xr binary, offline, and print {name: {exit, would_succeed}} as JSON.

Usage: probe.py <xr> <probes-json>

Each probe runs with an empty scratch home and token store and every X endpoint pointed at a closed loopback port, so
no probe holds a credential or reaches X.
"""

import json
import os
import subprocess
import sys
import tempfile

CLOSED = "http://127.0.0.1:1"


def run(xr, probe):
    with tempfile.TemporaryDirectory() as home:
        env = {
            "PATH": "/usr/bin:/bin",
            "HOME": home,
            "XURL_TOKEN_STORE": os.path.join(home, "auth.yml"),
            "API_BASE_URL": CLOSED,
            "TOKEN_URL": CLOSED,
            "AUTH_URL": CLOSED,
            "XURL_RATES_URL": "off",
            "NO_COLOR": "1",
        }
        env.update(probe.get("env", {}))
        done = subprocess.run([xr, *probe["argv"]], env=env, capture_output=True, text=True, timeout=60, check=False)
    result = {"exit": done.returncode, "would_succeed": None}
    try:
        result["would_succeed"] = json.loads(done.stdout).get("would_succeed")
    except (ValueError, AttributeError):
        pass
    return result


def main(argv):
    xr, probes_json = argv
    probes = json.loads(probes_json)
    print(json.dumps({probe["name"]: run(xr, probe) for probe in probes}, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
