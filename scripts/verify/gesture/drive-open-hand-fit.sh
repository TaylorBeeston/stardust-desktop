#!/usr/bin/env bash
# Open-hand fitting through the real lab UI (private instance), SYNTHETIC sim hand. Open hand
# is a POSE (no hold/rearm gesture): validation counts rising edges of its latch.
#   Target gesture x2 -> open_hand; Fit: 2 open hands (~98 mm), a half-open confuser (~84 mm,
#   above the starter's 80 mm enter) and a rest; Confirm. Held-out: 2 open + half-open;
#   Confirm; Validate -> the STARTER fails (it opens on the half-open hand). Fit -> enter
#   between 84 and 98 mm. Fresh held-out takes; Validate -> passes; Commit; replay equality.
# Usage: scripts/verify/gesture/drive-open-hand-fit.sh   (exit 0 only if every check passes)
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
  "$H" press "Target gesture"; "$H" press "Target gesture"
  rec "Rec fit open hand" open-hand
  rec "Rec fit open hand" open-hand
  rec "Rec fit negative" half-open
  rec "Rec fit negative" rest
  "$H" press "Confirm labels"
  rec "Rec held-out open hand" open-hand
  rec "Rec held-out open hand" open-hand
  rec "Rec held-out negative" half-open
  "$H" press "Confirm labels"
  "$H" press "Validate"; sleep 1; "$H" shot starter-validated >/dev/null
  "$H" press "Fit"; sleep 1; "$H" shot open-fit-candidate >/dev/null
  rec "Rec held-out open hand" open-hand
  rec "Rec held-out open hand" open-hand
  rec "Rec held-out negative" half-open
  rec "Rec held-out negative" rest
  "$H" press "Confirm labels"
  "$H" press "Validate"; sleep 1; "$H" shot open-validated >/dev/null
  "$H" press "Commit"; sleep 1
  "$H" lab inspect > "$E/inspect-final.json"
  "$H" lab replay > "$E/replay.jsonl"; echo "replay_exit=$?" > "$E/replay-exit.txt"
} 2>&1 | tee -a "$E/open.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"; cp -a "$RUNDIR/data" "$E/data-before-down"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
fits = [e["detail"] for e in ev if e["event"] == "fit"]
vals = [e["detail"] for e in ev if e["event"] == "validate"]
reports = [json.loads((E / "data-before-down" / "reports" / v["report_file"]).read_text()) for v in vals]
og = [r.get("per_gesture", {}).get("open_hand", {}) for r in reports]
insp = json.loads((E / "inspect-final.json").read_text())
hist = insp["profile"]["history"]
replay = [json.loads(l) for l in (E / "replay.jsonl").read_text().splitlines() if l.strip()]
fit = fits[-1] if fits else {}
changed = dict((k, (a, b)) for k, a, b in fit.get("changed", []))
enter = changed.get("pose.open_hand.spread.enter_m", (None, None))[1]
checks = {
    "target switched to open_hand": any(e["event"] == "target" and e["detail"]["target"] == "open_hand" for e in ev),
    "starter validated on open_hand and FAILED (opened on the half-open hand)": len(vals) >= 1 and vals[0]["verdict"]["kind"] != "passed" and og[0].get("false_events", 0) >= 1,
    "open-hand fit: enter between the half-open (84 mm) and open (98 mm) peaks": fit.get("outcome") == "candidate" and enter is not None and 0.086 <= enter <= 0.096,
    "fit explanation names the peak spreads": any("narrowest peak spread" in x for x in fit.get("explanation", [])),
    "fitted candidate validated: 2/2 recalled, 0 false, 0 duplicates": len(vals) >= 2 and vals[-1]["verdict"]["kind"] == "passed" and (og[-1].get("recalled"), og[-1].get("false_events"), og[-1].get("duplicate_completions")) == (2, 0, 0),
    "only open_hand was required (pinch/palm-up unchanged)": len(reports) >= 2 and reports[-1].get("required_gestures") == ["open_hand"],
    "rev1 carries the fitted open-hand enter": bool(hist) and hist[0]["changed_from_starter"].get("pose.open_hand.spread.enter_m") == enter,
    "11 takes, replay equal": len(replay) == 11 and all(r.get("equal") for r in replay),
}
(E / "open-summary.json").write_text(json.dumps({"checks": checks, "fit": fit, "open_hand_results": og, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
print("enter", enter, "starter", og[0] if og else None)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
[[ -f "$E/open-summary.json" ]] || rc=1
echo "open rc=$rc evidence=$E"
exit "$rc"
