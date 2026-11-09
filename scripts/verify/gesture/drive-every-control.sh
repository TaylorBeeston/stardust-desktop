#!/usr/bin/env bash
# Every control in the lab, operated by the SIMULATED HAND only (real renderer, private
# instance): every button id the lab declares (UI_HOME) is poked with the index fingertip and
# must press exactly once; every dial is turned with the pinch-and-sweep gesture and must
# move its own value. Hidden controls are revealed the way a person would, by poking their
# step chip (or the Inspector toggle) with the same hand. No pointer click is used at all.
# Since milestone 7: the guided flow (Teach takes, six Discard chips, all three Save fixes,
# Save, Play, Done) and then the expert pipeline in the Inspector. Destructive controls come
# late, and Close lab is the very last press: the lab must exit by itself.
# Usage: scripts/verify/gesture/drive-every-control.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
mark() { echo "MARK $1 $(grep -c '' "$RUNDIR/logs/lab.log")" >> "$E/marks.txt"; }
P() { "$H" hand-press "$1" || touch "$E/FAILED"; }
take() { P "$1"; "$H" hands play "$2" || touch "$E/FAILED"; P "Stop take"; }
{
  "$H" doctor > "$E/doctor.txt" || touch "$E/FAILED"
  "$H" shot before >/dev/null
  P "Inspector"; P "Inspector"
  P "Done"; P "Done: back"
  for s in Pick Teach Try Save Play; do P "Step: $s"; done
  P "Play: reset"
  P "Target: palm-up"; P "Target: open hand"; P "Target: pinch"
  # guided: three fit takes (auto-fit), then Save with no checks -> "record check takes"
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  P "Step: Save"; P "Save"; P "Fix: record"
  # three more FIT takes through the Inspector, so six discardable chips exist; discard all
  take "Rec fit pinch" pinch; take "Rec fit pinch" pinch; take "Rec fit negative" near-miss
  P "Confirm labels"
  for i in 1 2 3 4 5 6; do P "Discard $i"; done
  # rebuild: fit pool, then fresh checks
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  # too loose -> Save says a near-miss counted -> Make it stricter
  mark pe;  "$H" hand-turn "Pinch enter" -720 || touch "$E/FAILED"
  mark pe2; P "Step: Save"; P "Save"; P "Fix: tighten"
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  # too strict -> Save says pinches were missed -> Make it looser
  mark pe3; "$H" hand-turn "Pinch enter" 1080 || touch "$E/FAILED"
  mark pe4; P "Step: Save"; P "Save"; P "Fix: loosen"
  P "Try: re-fit"
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  P "Step: Save"; P "Save"; P "Save: play"
  "$H" shot saved >/dev/null
  # the expert pipeline (Inspector), unchanged ids
  take "Rec held-out pinch" pinch
  take "Rec held-out negative" near-miss
  P "Ghost guidance"; P "Ghost guidance"; P "Ghost guidance"
  # three pinches in one take, so there are several ranges to step through
  P "Rec held-out pinch"; "$H" hands play pinch-x3 || touch "$E/FAILED"; P "Stop take"
  P "Suggest ranges"
  mark rs;  "$H" hand-turn "Range start" 36 || touch "$E/FAILED"
  mark re;  "$H" hand-turn "Range end" -36 || touch "$E/FAILED"
  mark nr;  P "Next range"
  P "Confirm labels"
  P "Fit"; P "Validate"; P "Commit"; P "Activate (all apps)"
  "$H" shot activated >/dev/null
  mark pa;  P "Target: palm-up"
  take "Rec fit palm-up" palm-up-hold
  take "Rec held-out palm-up" palm-up-hold
  mark pu;  "$H" hand-turn "Palm-up enter" 72 || touch "$E/FAILED"
  mark ph;  "$H" hand-turn "Palm-up hold" 72 || touch "$E/FAILED"
  mark oh;  P "Target: open hand"
  take "Rec fit open hand" open-hand
  take "Rec held-out open hand" open-hand
  mark oe;  "$H" hand-turn "Open-hand enter" 72 || touch "$E/FAILED"
  mark ex;  P "Export takes"
  P "Undo"; P "Exclude last"; P "Delete last take"
  "$H" shot after >/dev/null
  "$H" lab inspect > "$E/inspect-final.json"
  # last: Done -> Close lab; the lab process must exit by itself
  mark close; P "Done"; P "Close lab"
  mark end
} 2>&1 | tee -a "$E/every-control.log"
# a step inside the block failed (it runs in a subshell, so rc can't carry out of it)
[[ -e "$E/FAILED" ]] && { echo "a drive step failed (see the log above)"; rc=1; }
read -r LPID LST _ < "$RUNDIR/pids/lab"
gone=0
for _ in $(seq 1 50); do
  [[ "$(awk '{print $22}' "/proc/$LPID/stat" 2>/dev/null || true)" != "$LST" ]] && { gone=1; break; }
  sleep 0.1
done
echo "lab_exited=$gone" >> "$E/exited.txt"
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
log = (E / "lab-before-down.log").read_text(errors="replace")
lines = log.splitlines()
actions = (E / "actions.log").read_text(errors="replace")
homes = re.findall(r'UI_HOME "([^"]+)" "([^"]*)" "([^"]*)"', log)
dial_ids = {"Pinch enter", "Palm-up enter", "Palm-up hold", "Open-hand enter", "Range start", "Range end"}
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
    "hand turned Pinch enter both ways (only it moved)": moved("pe", "pe2", "pose.index_pinch.gap.enter_m") and moved("pe3", "pe4", "pose.index_pinch.gap.enter_m"),
    "hand turned Palm-up enter (only it moved)": moved("pu", "ph", "pose.palm_up.alignment.enter"),
    "hand turned Palm-up hold (only it moved)": moved("ph", "oh", "gesture.palm_up_hold.hold_ms"),
    "hand turned Open-hand enter (only it moved)": moved("oe", "ex", "pose.open_hand.spread.enter_m"),
    "six dials declared, six turned": dial_ids <= {h[0] for h in homes},
    "Save fixes: record, tighten, loosen each offered and used": all(k in by_id for k in ("Fix: record", "Fix: tighten", "Fix: loosen")),
    "Close lab: the lab logged closed and exited by itself": "\"event\":\"closed\"" in log and (E / "exited.txt").read_text().strip() == "lab_exited=1",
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
