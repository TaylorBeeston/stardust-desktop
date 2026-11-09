#!/usr/bin/env bash
# The playground (milestone 7) with the SIMULATED HAND in a private real renderer: open Play,
# carry three blocks into the ring with a pinch (reach, pinch, carry, let go), hold palm up
# for the light, push blocks off the stage with an open hand, then reset. Checks the
# playground's own LAB_EVENTs, the panel's challenge rows, and the lab's frame cost while
# playing (scene build p50 < 1 ms).
# Usage: scripts/verify/gesture/drive-playground.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
mark() { echo "MARK $1 $(grep -c '' "$RUNDIR/logs/lab.log")" >> "$E/marks.txt"; }
fail() { touch "$E/FAILED"; }
# the stage floor centre is STAGE_PALM minus the 9 cm drop; blocks sit 13 mm above it
read -r FX FY FZ <<< "$(python3 -I -c 'print(0.0, -0.26 - 0.09, -0.43)')"
block() { python3 -I -c "import sys; hx,hz=float(sys.argv[1]),float(sys.argv[2]); print(${FX}+hx, ${FY}+0.013+0.010, ${FZ}+hz)" "$1" "$2"; }
RING="$(python3 -I -c "print(${FX}+0.066, ${FY}, ${FZ}-0.004)")"
carry() { "$H" hands route 0.03 >/dev/null; "$H" hands carry $(block "$1" "$2") $RING || fail; "$H" hands home >/dev/null; sleep 1.2; }
{
  "$H" doctor > "$E/doctor.txt" || fail
  "$H" hand-press "Step: Play" || fail
  sleep 1; "$H" shot play-start >/dev/null || fail
  mark toss
  carry -0.072 0.034
  carry -0.040 0.062
  carry -0.036 0.004
  "$H" shot play-tossed >/dev/null || fail
  # push first: the starter open-hand band (enter 80 / exit 70 mm) keeps the sim's relaxed
  # 75 mm hand latched after one opening, so only the first opening is a fresh edge
  mark push
  "$H" hands play open-hand || fail
  sleep 1.5
  mark light
  # shoot the light mid-hold (the play command returns only when the script ends)
  ( "$H" hands play palm-up-long || fail ) &
  sleep 2.2; "$H" shot play-light >/dev/null || fail
  wait
  sleep 0.5
  "$H" shot play-done >/dev/null || fail
  # frame cost: wait for the lab's next 600-frame ui_perf sample taken on the Play step
  n0=$(grep -c '"step":"Play"' "$RUNDIR/logs/lab.log" || true)
  for _ in $(seq 1 120); do [[ $(grep -c '"step":"Play"' "$RUNDIR/logs/lab.log" || true) -gt $n0 ]] && break; sleep 0.5; done
  mark reset
  "$H" hand-press "Play: reset" || fail
  sleep 0.5; "$H" shot play-reset >/dev/null || fail
  mark end
} 2>&1 | tee -a "$E/playground.log"
[[ -e "$E/FAILED" ]] && { echo "a drive step failed (see the log above)"; rc=1; }
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
lines = (E / "lab-before-down.log").read_text(errors="replace").splitlines()
marks = {}
for l in (E / "marks.txt").read_text().splitlines():
    _, name, n = l.split(); marks[name] = int(n)
def events(a, b, kind):
    out = []
    for l in lines[marks[a]:marks[b]]:
        m = re.search(r"LAB_EVENT (\{.*\})", l)
        if m:
            d = json.loads(m.group(1))
            if d.get("event") == kind: out.append(d["detail"])
    return out
pg = lambda a, b, what: [d for d in events(a, b, "playground") if d["what"] == what]
perf = [d for d in events("toss", "end", "ui_perf") if d.get("step") == "Play"]
p50 = max((d["p50_us"] for d in perf), default=None)
layout = [json.loads(m.group(1)) for l in lines if (m := re.search(r"UI_LAYOUT (\{.*\})", l))]
checks = {
    "three pinch grabs, each released": len(pg("toss", "light", "grab")) >= 3 and len(pg("toss", "light", "release")) >= 3,
    "three blocks landed in the ring (toss 1, 2, 3)": [d["info"]["tossed"] for d in pg("toss", "light", "toss")][:3] == [1, 2, 3],
    "palm up lit the light and held it 2 s": bool(pg("light", "reset", "light_on")) and bool(pg("light", "reset", "light_held")),
    "open hand sent a push wave that moved blocks": any(d["info"]["moved"] > 0 for d in pg("push", "light", "push_wave")),
    "three blocks pushed off the stage": len(pg("push", "light", "pushed_off")) >= 3,
    "all three challenges done (all_done logged once)": len(pg("toss", "reset", "all_done")) == 1,
    "Play: reset cleared it": bool(pg("reset", "end", "reset")),
    "the Play step showed Play: reset": any(c["id"] == "Play: reset" for L in layout if L.get("step") == "Play" for c in L["controls"]),
    f"lab frame cost while playing: scene build p50 {p50} us < 1000": p50 is not None and p50 < 1000,
}
(E / "playground-summary.json").write_text(json.dumps({"checks": checks, "perf": perf, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "playground rc=$rc evidence=$E"
exit "$rc"
