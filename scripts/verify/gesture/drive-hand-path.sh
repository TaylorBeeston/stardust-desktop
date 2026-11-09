#!/usr/bin/env bash
# The lab operated by the SIMULATED HAND instead of the flatscreen pointer (real renderer,
# private instance). Buttons are molecules TouchPlanes: the hand's index tip pokes through
# them. Dials take the asteroids hand path: `pinch_strength() > 0.5` inside the dial, pull
# back, sweep. Both only register a hand that they CAPTURED, which the sim hand grants like
# the server's input methods do.
#   hand-press "Rec fit pinch" -> hands play pinch (in the zone) -> hand-press "Stop take"
#   -> hand-press "Confirm labels" -> hand-turn "Pinch enter" -90 (+2.5 mm) and +90 (back)
#   -> hand-press "Target: palm-up" -> hand-turn "Palm-up hold" +72 (-100 ms)
#   -> hand-press "Target: pinch" -> the hand back on the stage still recognises a pinch.
# Controls not shown in the current step are revealed by poking their step chip (the
# harness does that with the same hand); those navigation presses are checked separately.
# Usage: scripts/verify/gesture/drive-hand-path.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
mark() { echo "MARK $1 $(grep -c '' "$RUNDIR/logs/lab.log")" >> "$E/marks.txt"; }
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" shot before >/dev/null
  mark rec;      "$H" hand-press "Rec fit pinch" || rc=1
  mark pinch;    "$H" hands play pinch
  mark stop;     "$H" hand-press "Stop take" || rc=1
  mark confirm;  "$H" hand-press "Confirm labels" || rc=1
  mark turn1;    "$H" hand-turn "Pinch enter" -90 || rc=1; sleep 0.5; "$H" shot pinch-dial-turned-by-hand >/dev/null
  mark turn2;    "$H" hand-turn "Pinch enter" 90 || rc=1
  mark target;   "$H" hand-press "Target: palm-up" || rc=1
  mark turn3;    "$H" hand-turn "Palm-up hold" 72 || rc=1; sleep 0.5; "$H" shot hold-dial-turned-by-hand >/dev/null
  mark back;     "$H" hand-press "Target: pinch" || rc=1
  mark zone;     "$H" hands play rest; "$H" hands play pinch; sleep 0.5
  mark end
  "$H" shot after >/dev/null
} 2>&1 | tee -a "$E/hand-path.log"
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"; cp "$RUNDIR/logs/hands.log" "$E/hands-before-down.log"
cp -a "$RUNDIR/data" "$E/data-before-down"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
lines = (E / "lab-before-down.log").read_text(errors="replace").splitlines()
marks = {}
for l in (E / "marks.txt").read_text().splitlines():
    _, name, n = l.split(); marks[name] = int(n)
def window(a, b):
    return lines[marks[a]:marks[b]]
def events(ls, kind=None):
    out = []
    for l in ls:
        m = re.search(r"LAB_EVENT (\{.*\})", l)
        if m:
            d = json.loads(m.group(1))
            if kind is None or d.get("event") == kind:
                out.append(d)
    return out
def all_presses(ls):
    return [re.sub(r".*UI_PRESSED ", "", l) for l in ls if "UI_PRESSED" in l]
NAV = lambda p: p.startswith("Goto(") or p == "Inspector"
def presses(ls):
    # actions only: step-chip navigation (Goto) and the Inspector toggle are how a hidden
    # control is revealed (milestone 7: the expert pipeline lives in the Inspector)
    return [p for p in all_presses(ls) if not NAV(p)]
def navs(ls):
    return [p for p in all_presses(ls) if NAV(p)]
def dial_last(ls, key):
    v = [d for d in events(ls, "dial") if key in d]
    return (v[-1][key], {d["id"] for d in v}) if v else (None, set())
hands = (E / "hands-before-down.log").read_text(errors="replace")
grants, releases = hands.count("CAPTURE granted"), hands.count("CAPTURE released")
mm1, ids1 = dial_last(window("turn1", "turn2"), "display_mm")
mm2, ids2 = dial_last(window("turn2", "turn3"), "display_mm")
ms3, ids3 = dial_last(window("turn3", "back"), "display_ms")
sealed = events(window("stop", "confirm"), "take_sealed")
zone = [d for d in events(window("zone", "end"), "preview_gesture") if d["detail"]["gesture"] == "index_pinch" and d["detail"]["transition"] == "completed"]
checks = {
    "poke pressed Rec fit pinch exactly once": presses(window("rec", "pinch")) == ["Rec(FitPinch)"],
    "poke pressed Stop take exactly once and the take sealed": presses(window("stop", "confirm")) == ["Stop"] and len(sealed) == 1,
    "the take recorded the hand's pinch in the zone": bool(sealed) and sealed[0]["detail"]["live_completions"] == 1,
    "poke pressed Confirm labels exactly once": presses(window("confirm", "turn1")) == ["Confirm"] and bool(events(window("confirm", "turn1"), "labels_confirmed")),
    "pinch-turn -90° raised pinch enter by 2.5 mm (25.0 -> 27.5)": mm1 is not None and abs(mm1 - 27.5) < 0.06 and ids1 == {"pose.index_pinch.gap.enter_m"},
    "pinch-turn +90° brought it back (27.5 -> 25.0)": mm2 is not None and abs(mm2 - 25.0) < 0.06,
    "pinch-turn +72° on Palm-up hold: 300 -> 200 ms, no other dial moved": ms3 is not None and abs(ms3 - 200.0) < 1.5 and ids3 == {"gesture.palm_up_hold.hold_ms"},
    "no button pressed while turning dials": presses(window("turn1", "target")) == [] and presses(window("turn3", "back")) == [],
    "poke chose the palm-up target exactly once": presses(window("target", "turn3")) == ['SetTarget("palm_up_hold")'],
    "poke chose the pinch target again exactly once": presses(window("back", "zone")) == ['SetTarget("index_pinch")'],
    "hidden controls were revealed by poking their step chip or the Inspector": all(n in ("Goto(Pick)", "Goto(Teach)", "Goto(Try)", "Inspector") for n in navs(window("rec", "end"))) and "Goto(Try)" in navs(window("turn1", "turn2")) and "Inspector" in navs(window("rec", "pinch")),
    "every capture the hand granted was released": grants >= 8 and grants == releases,
    "back in the zone, the hand's pinch is still recognised": len(zone) == 1,
}
(E / "hand-path-summary.json").write_text(json.dumps({"checks": checks, "dial_values": {"pinch_after_-90": mm1, "pinch_after_+90": mm2, "hold_after_+72": ms3}, "captures": {"granted": grants, "released": releases}, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "hand-path rc=$rc evidence=$E"
exit "$rc"
