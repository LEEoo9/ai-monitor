#!/usr/bin/env python3
"""Generate muse-status.json for the fly-island Muse （宙斯） module.

Reads `subscription-status status` output plus a small local state file and
writes the JSON the island reads from
%APPDATA%\\com.flyisland.app\\muse-status.json on the user's PC.

State file (default: muse-state.txt next to this script), two lines:
    working|waiting|idle
    one-line status text

Usage:
    python3 write_muse_status.py [--state-file PATH] [--out PATH]

No secrets are read or written. Sync the output to the PC however you like
(e.g. the Muse device file write); refresh at least every 10 minutes or the
island shows offline.
"""

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent


def parse_subscription(text: str) -> dict:
    """Pull usage percent, reset time and extra tokens out of the brief."""
    result = {"usagePercent": None, "usageResetAt": None, "extraTokensRemaining": None}
    match = re.search(r"Usage:\s*(\d+(?:\.\d+)?)%", text)
    if match:
        result["usagePercent"] = float(match.group(1))
    match = re.search(r"resets\s+(.+?)\s*$", text, re.MULTILINE)
    if match:
        result["usageResetAt"] = match.group(1).strip()
    # 額外符元: 已使用 0%（剩下 40 億個符元） / extra tokens remaining forms.
    match = re.search(r"剩下\s*([\d.]+)\s*億", text)
    if match:
        result["extraTokensRemaining"] = int(float(match.group(1)) * 100_000_000)
    else:
        match = re.search(r"([\d,]+)\s*(?:extra tokens|tokens remaining)", text, re.IGNORECASE)
        if match:
            result["extraTokensRemaining"] = int(match.group(1).replace(",", ""))
    return result


def read_state(path: Path) -> tuple[str, str]:
    try:
        lines = path.read_text(encoding="utf-8").strip().splitlines()
    except OSError:
        return "idle", ""
    state = lines[0].strip() if lines else "idle"
    if state not in ("working", "waiting", "idle"):
        state = "idle"
    return state, (lines[1].strip() if len(lines) > 1 else "")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state-file", default=str(HERE / "muse-state.txt"))
    parser.add_argument("--out", default=str(HERE / "muse-status.json"))
    args = parser.parse_args()

    try:
        brief = subprocess.run(
            ["subscription-status", "status"],
            capture_output=True, text=True, timeout=30, check=False,
        ).stdout
    except (OSError, subprocess.TimeoutExpired):
        brief = ""

    state, status_text = read_state(Path(args.state_file))
    payload = {
        **parse_subscription(brief),
        "state": state,
        "statusText": status_text or None,
        "updatedAt": int(time.time() * 1000),
    }
    out = Path(args.out)
    tmp = out.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    tmp.replace(out)
    print(out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
