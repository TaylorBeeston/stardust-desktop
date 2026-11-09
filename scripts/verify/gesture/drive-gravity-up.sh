#!/usr/bin/env bash
# Gravity-aware palm-up, real renderer: the lab's observation frame is tilted 40° (simulated
# non-level lab space, GESTURE_LAB_TILT_DEG). The SYNTHETIC sim hand holds palm-up in WORLD
# terms. Two runs:
#   stage    : up from the server's stardust-stage reference -> palm-up recognised
#   assumed  : GESTURE_UP_SOURCE=assumed (lab +Y)            -> underestimated, not recognised
# Each run records a palm-up take; per-sample up_source and the held alignment are checked
# from the raw take. Usage: scripts/verify/gesture/drive-gravity-up.sh
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
rc=0
SUMMARY=""
for variant in stage assumed; do
  if [[ $variant == assumed ]]; then export GESTURE_UP_SOURCE=assumed; else unset GESTURE_UP_SOURCE; fi
  export GESTURE_LAB_TILT_DEG=40
  "$H" up || { "$H" down || true; rc=1; continue; }
  E=$("$H" evidence)
  echo "variant=$variant tilt=40" > "$E/gravity-variant.txt"
  {
    "$H" doctor > "$E/doctor.txt" || rc=1
    "$H" press "Target: palm-up"
    "$H" hands play rest
    "$H" press "Rec fit palm-up"; "$H" hands play palm-up-hold; "$H" press "Stop take"; sleep 1
    "$H" shot palm-up-tilted-$variant >/dev/null
  } 2>&1 | tee -a "$E/gravity.log"
  RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
  cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"; cp -a "$RUNDIR/data" "$E/data-before-down"
  python3 -I - "$E" "$variant" <<'PY' || rc=1
import json, math, re, sys
from pathlib import Path
E, variant = Path(sys.argv[1]), sys.argv[2]
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
upref = [e["detail"] for e in ev if e["event"] == "up_reference"]
comps = [e for e in ev if e["event"] == "preview_gesture" and e["detail"]["gesture"] == "palm_up_hold" and e["detail"]["transition"] == "completed"]
take = sorted((E / "data-before-down" / "takes").iterdir())[0]
def rot(q, v):
    x, y, z, w = q; t = [2 * (y * v[2] - z * v[1]), 2 * (z * v[0] - x * v[2]), 2 * (x * v[1] - y * v[0])]
    return [v[0] + w * t[0] + (y * t[2] - z * t[1]), v[1] + w * t[1] + (z * t[0] - x * t[2]), v[2] + w * t[2] + (x * t[1] - y * t[0])]
sources, ups, aligns = set(), [], []
for line in (take / "inputs.jsonl").read_text().splitlines():
    d = json.loads(line)
    if d.get("kind") != "observed":
        continue
    s = d["sample"]; sources.add(s["up_source"])
    palm = next(j for j in s["joints"] if j["joint"] == "palm")
    n = rot(palm["orientation_xyzw"], [0, -1, 0]); u = s["up"]
    ups.append(u); aligns.append(sum(a * b for a, b in zip(n, u)))
best = max(aligns)
expect_stage = variant == "stage"
checks = {
    "up reference availability as configured": bool(upref) and upref[0]["stage_available"] == expect_stage and upref[0]["tilt_deg"] == 40,
    "every sample records the up source used": sources == ({"stage_reference"} if expect_stage else {"assumed_space_convention"}),
    "stage up is tilted in the lab frame (≈40°)" if expect_stage else "assumed up is the lab frame +Y": (abs(math.degrees(math.acos(max(-1, min(1, ups[-1][1])))) - 40) < 3) if expect_stage else ups[-1] == [0.0, 1.0, 0.0],
    "held alignment ≈ world value (≥0.95)" if expect_stage else "held alignment underestimated (<0.80)": (best >= 0.95) if expect_stage else (best < 0.80),
    "palm-up hold recognised" if expect_stage else "palm-up hold NOT recognised": (len(comps) >= 1) if expect_stage else (len(comps) == 0),
}
(E / "gravity-summary.json").write_text(json.dumps({"variant": variant, "checks": checks, "best_alignment": best, "last_up": ups[-1], "completions": len(comps), "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + f"[{variant}] " + k)
print(f"[{variant}] best alignment {best:.3f} last up {ups[-1]} completions {len(comps)}")
sys.exit(0 if all(checks.values()) else 1)
PY
  "$H" down || rc=1
  SUMMARY="$SUMMARY $variant=$E"
done
unset GESTURE_UP_SOURCE GESTURE_LAB_TILT_DEG
echo "gravity rc=$rc evidence:$SUMMARY"
exit "$rc"
