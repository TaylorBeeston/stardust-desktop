#!/usr/bin/env bash
# Shared-profile robustness through the real renderer (private instance), SYNTHETIC sim hand.
# The lab commits and activates rev 1; the separate add-on demo hot-reloads it. Then the
# shared ACTIVE file in the PRIVATE run's data dir is damaged the way a crashed or newer
# writer would leave it:
#   truncated   -> demo warns, keeps rev 1, still completes a pinch under rev 1
#   newer (v2)  -> demo says "written by a newer format", keeps rev 1
#   re-activate -> the lab's "Activate (all apps)" button (atomic write) -> demo back on rev 1
# Usage: scripts/verify/gesture/drive-profile-robustness.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
mark() { echo "MARK $1 $(date +%s.%N)" >> "$E/marks.txt"; }
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  for k in "fit pinch:pinch" "fit pinch:pinch" "fit negative:near-miss" "held-out pinch:pinch" "held-out pinch:pinch" "held-out negative:near-miss"; do
    "$H" press "Rec ${k%%:*}"; "$H" hands play "${k##*:}"; "$H" press "Stop take"
  done
  "$H" press "Confirm labels"; "$H" press "Fit"; "$H" press "Validate"; "$H" press "Commit"
  "$H" press "Activate (all apps)"; sleep 2
  "$H" shot activated-rev1 >/dev/null
  ACTIVE=$(find "$RUNDIR/data" -name ACTIVE -type f | head -1)
  [[ -n $ACTIVE && $ACTIVE == "$RUNDIR"/* ]] || { echo "no private ACTIVE file"; exit 1; }
  echo "$ACTIVE" > "$E/active-path.txt"; cp "$ACTIVE" "$E/ACTIVE.good"
  mark truncated
  python3 -I -c 'import sys; p=sys.argv[1]; b=open(p,"rb").read(); open(p,"wb").write(b[:len(b)//2])' "$ACTIVE"
  sleep 2; "$H" shot truncated >/dev/null
  "$H" hands play rest; "$H" hands play pinch; sleep 1
  mark newer
  python3 -I -c 'import json,sys; g=json.load(open(sys.argv[2])); g["schema"]="stardust-gestures-activation-v2"; open(sys.argv[1],"w").write(json.dumps(g))' "$ACTIVE" "$E/ACTIVE.good"
  sleep 2; "$H" shot newer-format >/dev/null
  mark reactivated
  "$H" press "Activate (all apps)"; sleep 2
  "$H" hands play rest; "$H" hands play pinch; sleep 1
  "$H" shot reactivated >/dev/null
} 2>&1 | tee -a "$E/robustness.log"
cp "$RUNDIR/logs/demo.log" "$E/demo-before-down.log"
cp -a "$RUNDIR/data" "$E/data-before-down"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
log = (E / "demo-before-down.log").read_text(errors="replace")
lines = log.splitlines()
ev = []  # (line index, event, detail) in log order
for n, l in enumerate(lines):
    m = re.search(r"DEMO_EVENT (\{.*\})", l)
    if m:
        d = json.loads(m.group(1)); ev.append((n, d["event"], d["detail"]))
prof = [d for _, k, d in ev if k == "profile"]
comps = [g for _, k, g in ev if k == "gesture" and g.get("transition") == "completed" and g.get("gesture") == "index_pinch"]
line_of = lambda pred: next((n for n, k, d in ev if k == "profile" and pred(d)), None)
l_trunc, l_newer = line_of(lambda d: "unreadable" in d["status"]), line_of(lambda d: "newer format (v2)" in d["status"])
damaged_comps = [d for n, k, d in ev if k == "gesture" and d.get("transition") == "completed" and l_trunc is not None and l_newer is not None and l_trunc < n < l_newer]
warns = [l for l in lines if "WARN" in l and "keeping the last good profile" in l]
i_trunc = next((i for i, p in enumerate(prof) if p["status"].startswith("error:") and "unreadable" in p["status"]), None)
i_newer = next((i for i, p in enumerate(prof) if "newer format (v2)" in p["status"]), None)
after = prof[i_newer + 1:] if i_newer is not None else []
checks = {
    "demo hot-reloaded rev 1 from the lab's activation": any(p.get("revision") == 1 for p in prof),
    "truncated ACTIVE: error status, keeping rev 1": i_trunc is not None and prof[i_trunc]["status"].endswith("keeping rev 1"),
    "a clear WARN was logged for each damaged file": len(warns) >= 2 and all("rev 1" in w for w in warns),
    "pinch still completed under rev 1 while ACTIVE was damaged": bool(damaged_comps) and all(g.get("revision") == 1 for g in damaged_comps),
    "newer format: says so and keeps rev 1": i_newer is not None and prof[i_newer]["status"].endswith("keeping rev 1"),
    "re-activate through the UI recovers rev 1": any(p.get("revision") == 1 and p["status"].startswith("rev 1") for p in after),
    "no temp files left in the profile dir": not [p for p in (E / "data-before-down").rglob("*.tmp")],
}
(E / "robustness-summary.json").write_text(json.dumps({"checks": checks, "profile_events": prof, "warnings": warns, "completions_while_damaged": damaged_comps, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
for w in warns:
    print("warn:", w[-220:])
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "robustness rc=$rc evidence=$E"
exit "$rc"
