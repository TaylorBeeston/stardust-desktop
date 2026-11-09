#!/usr/bin/env bash
# Every control in the lab, operated by the SIMULATED HAND only (real renderer, private
# instance): every button id the lab declares (UI_HOME) is poked with the index fingertip and
# must press exactly once; every dial is turned with the pinch-and-sweep gesture and must
# move its own value. Hidden controls are revealed the way a person would, by poking their
# step chip (or the Inspector toggle) with the same hand. No pointer click is used at all.
# Destructive controls (Undo, Exclude last, Delete last take) come last.
# Usage: scripts/verify/gesture/drive-every-control.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
mark() { echo "MARK $1 $(grep -c '' "$RUNDIR/logs/lab.log")" >> "$E/marks.txt"; }
P() { "$H" hand-press "$1" || rc=1; }
take() { P "$1"; "$H" hands play "$2" || rc=1; P "Stop take"; }
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" shot before >/dev/null
  P "Inspector"; P "Inspector"
  for s in Choose Record Test Review Fit Validate Activate; do P "Step: $s"; done
  P "Target: palm-up"; P "Target: open hand"; P "Target: pinch"
  take "Rec fit pinch" pinch
  take "Rec fit pinch" pinch
  take "Rec fit negative" near-miss
  take "Rec held-out pinch" pinch
  take "Rec held-out pinch" pinch
  take "Rec held-out negative" near-miss
  P "Confirm labels"
  P "Ghost guidance"; P "Ghost guidance"; P "Ghost guidance"
  # three pinches in one take, so there are several ranges to step through
  P "Rec held-out pinch"; "$H" hands play pinch-x3 || rc=1; P "Stop take"
  P "Suggest ranges"
  mark rs;  "$H" hand-turn "Range start" 36 || rc=1
  mark re;  "$H" hand-turn "Range end" -36 || rc=1
  mark nr;  P "Next range"
  P "Confirm labels"
  P "Fit"
  mark pe;  "$H" hand-turn "Pinch enter" -90 || rc=1
  mark pe2; "$H" hand-turn "Pinch enter" 90 || rc=1
  mark val; P "Validate"
  P "Commit"; P "Activate (all apps)"
  "$H" shot activated >/dev/null
  P "Target: palm-up"
  take "Rec fit palm-up" palm-up-hold
  take "Rec held-out palm-up" palm-up-hold
  mark ph;  "$H" hand-turn "Palm-up hold" 72 || rc=1
  mark oh;  P "Target: open hand"
  take "Rec fit open hand" open-hand
  take "Rec held-out open hand" open-hand
  P "Export takes"
  P "Undo"; P "Exclude last"; P "Delete last take"
  mark end
  "$H" shot after >/dev/null
  "$H" lab inspect > "$E/inspect-final.json"
} 2>&1 | tee -a "$E/every-control.log"
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
log = (E / "lab-before-down.log").read_text(errors="replace")
lines = log.splitlines()
actions = (E / "actions.log").read_text(errors="replace")
homes = re.findall(r'UI_HOME "([^"]+)" "([^"]*)" "([^"]*)"', log)
dial_ids = {"Pinch enter", "Palm-up hold", "Range start", "Range end"}
button_ids = {h[0] for h in homes} - dial_ids
pressed = re.findall(r'hand-press "([^"]+)" at \S+ yaw=\S+ presses=(\d+) -> (\S+)', actions)
by_id = {}
for i, n, cmd in pressed:
    by_id.setdefault(i, []).append((int(n), cmd))
marks = {}
for l in (E / "marks.txt").read_text().splitlines():
    _, name, n = l.split(); marks[name] = int(n)
def dial_events(a, b):
    out = []
    for l in lines[marks[a]:marks[b]]:
        m = re.search(r"LAB_EVENT (\{.*\})", l)
        if m:
            d = json.loads(m.group(1))
            if d.get("event") == "dial":
                out.append(d)
    return out
def moved(a, b, key):
    ev = dial_events(a, b)
    return bool(ev) and {d["id"] for d in ev} == {key}
missing = sorted(button_ids - set(by_id))
not_once = sorted(i for i, v in by_id.items() if any(n != 1 for n, _ in v))
checks = {
    f"every declared button ({len(button_ids)}) was poked by the hand": not missing,
    "every poke pressed exactly once": not not_once,
    "no pointer click anywhere (hand only)": not re.search(r"^\S+ (click|press|turn|drag|circle|mouse) ", actions, re.M),
    "hand turned Range start (only it moved)": moved("rs", "re", "range.start_ms"),
    "hand turned Range end (only it moved)": moved("re", "nr", "range.end_ms"),
    "hand turned Pinch enter both ways (only it moved)": moved("pe", "pe2", "pose.index_pinch.gap.enter_m") and moved("pe2", "val", "pose.index_pinch.gap.enter_m"),
    "hand turned Palm-up hold (only it moved)": moved("ph", "oh", "gesture.palm_up_hold.hold_ms"),
    "four dials declared, four turned": dial_ids <= {h[0] for h in homes},
}
summary = {"checks": checks, "buttons": sorted(button_ids), "missing": missing, "not_exactly_once": not_once, "presses": {k: v for k, v in sorted(by_id.items())}, "passed": all(checks.values())}
(E / "every-control-summary.json").write_text(json.dumps(summary, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
if missing: print("missing:", missing)
if not_once: print("not exactly once:", not_once)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "every-control rc=$rc evidence=$E"
exit "$rc"
