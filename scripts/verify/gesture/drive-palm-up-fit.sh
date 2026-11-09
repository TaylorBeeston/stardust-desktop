#!/usr/bin/env bash
# Palm-up fitting through the real lab UI (private instance), SYNTHETIC sim hand:
#   Target gesture -> palm-up; 2 natural palm-up holds + tilt + brief-flash confusers (Fit);
#   Confirm; Fit; 2 held-out palm-up + 2 held-out confusers; Confirm; Validate; Commit;
#   Activate (all apps); a fresh palm-up hold completes under the new revision in the lab and
#   in the separate demo app; replay equality for every take.
# Usage: scripts/verify/gesture/drive-palm-up-fit.sh   (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
rec() { "$H" press "$1"; "$H" hands play "$2"; "$H" press "Stop take"; }
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" shot before >/dev/null
  "$H" press "Target gesture"
  rec "Rec fit palm-up" palm-up-hold
  rec "Rec fit palm-up" palm-up-hold
  rec "Rec fit negative" palm-tilt
  rec "Rec fit negative" palm-up-brief
  "$H" press "Confirm labels"
  "$H" press "Fit"; sleep 1; "$H" shot palm-fit-candidate >/dev/null
  rec "Rec held-out palm-up" palm-up-hold
  rec "Rec held-out palm-up" palm-up-hold
  rec "Rec held-out negative" palm-tilt
  rec "Rec held-out negative" palm-up-brief
  "$H" press "Confirm labels"
  "$H" press "Validate"; sleep 1; "$H" shot palm-validated >/dev/null
  "$H" press "Commit"
  "$H" press "Activate (all apps)"; sleep 1
  "$H" hands play rest; "$H" hands play palm-up-hold; sleep 1
  "$H" shot after >/dev/null
  "$H" lab inspect > "$E/inspect-final.json"
  "$H" lab replay > "$E/replay.jsonl"; echo "replay_exit=$?" > "$E/replay-exit.txt"
} 2>&1 | tee -a "$E/palm.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"; cp "$RUNDIR/logs/demo.log" "$E/demo-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
demo = [json.loads(m) for m in re.findall(r"DEMO_EVENT (\{.*\})", (E / "demo-before-down.log").read_text(errors="replace"))]
fits = [e["detail"] for e in ev if e["event"] == "fit"]
vals = [e["detail"] for e in ev if e["event"] == "validate"]
insp = json.loads((E / "inspect-final.json").read_text())
hist = insp["profile"]["history"]
replay = [json.loads(l) for l in (E / "replay.jsonl").read_text().splitlines() if l.strip()]
fit = fits[-1] if fits else {}
changed = dict((k, (a, b)) for k, a, b in fit.get("changed", []))
enter = changed.get("pose.palm_up.alignment.enter", (None, None))[1]
checks = {
    "target switched to palm_up_hold": any(e["event"] == "target" and e["detail"]["target"] == "palm_up_hold" for e in ev),
    "palm-up fit produced a bounded candidate": fit.get("outcome") == "candidate" and enter is not None and 0.6 <= enter <= 0.95,
    "fit explanation names held alignment": any("weakest held alignment" in x for x in fit.get("explanation", [])),
    "validation passed": bool(vals) and vals[-1]["verdict"]["kind"] == "passed",
    "rev1 carries the fitted palm-up enter": bool(hist) and hist[0]["changed_from_starter"].get("pose.palm_up.alignment.enter") == enter,
    "lab completes palm_up_hold under rev1 after activation": any(e["event"] == "preview_gesture" and e["detail"]["gesture"] == "palm_up_hold" and e["detail"]["transition"] == "completed" and e["detail"]["profile_revision"] == 1 for e in ev),
    "demo app completes palm_up_hold under rev1": any(d["event"] == "gesture" and d["detail"].get("gesture") == "palm_up_hold" and d["detail"].get("transition") == "completed" and d["detail"].get("revision") == 1 for d in demo),
    "8 takes, replay equal": len(replay) == 8 and all(r.get("equal") for r in replay),
}
(E / "palm-summary.json").write_text(json.dumps({"checks": checks, "fit": fit, "validate": vals, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
[[ -f "$E/palm-summary.json" ]] || rc=1
echo "palm rc=$rc evidence=$E"
exit "$rc"
