#!/usr/bin/env bash
# The milestone-7 guided flow, end to end, operated by the SIMULATED HAND (real renderer,
# private instance): Pick → Teach (takes split fit/check at record time, auto-fit after
# enough) → Try (the draft recognises live; a dial nudge changes what it recognises at once)
# → Save (one poke: validate + commit + activate; a failure is plain words with a fix) →
# Play → Done → Close lab (the lab process exits by itself).
# Usage: scripts/verify/gesture/drive-guided-flow.sh  (exit 0 only if every check passes)
#   (env) GUIDED_ROUND=r2  prefixes the review frames (render-and-critique rounds)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
R="${GUIDED_ROUND:-g}"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
mark() { echo "MARK $1 $(grep -c '' "$RUNDIR/logs/lab.log")" >> "$E/marks.txt"; }
P() { "$H" hand-press "$1" || touch "$E/FAILED"; }
shot() { "$H" shot "$1" >/dev/null || touch "$E/FAILED"; }
take() { P "$1"; "$H" hands play "$2" || touch "$E/FAILED"; P "Stop take"; }
{
  "$H" doctor > "$E/doctor.txt" || touch "$E/FAILED"
  shot "$R-pick"
  P "Target: pinch"
  mark teach
  P "Step: Teach"
  shot "$R-teach-empty"
  P "Teach: example"; shot "$R-recording"; "$H" hands play pinch || touch "$E/FAILED"; P "Stop take"
  take "Teach: example" pinch
  take "Teach: near-miss" near-miss
  mark fitted
  take "Teach: example" pinch
  take "Teach: example" pinch
  take "Teach: near-miss" near-miss
  shot "$R-teach"
  mark try
  P "Step: Try"
  shot "$R-try-idle"
  mark nm1;   "$H" hands play near-miss || touch "$E/FAILED"
  mark pin1;  "$H" hands play pinch || touch "$E/FAILED"
  shot "$R-try-caught"
  # loosen the band far past the near-miss: the SAME near-miss now counts, live
  mark dial;  "$H" hand-turn "Pinch enter" -720 || touch "$E/FAILED"
  mark nm2;   "$H" hands play near-miss || touch "$E/FAILED"
  shot "$R-try-pinned"
  mark save1
  P "Step: Save"; P "Save"
  shot "$R-save-problem"
  mark fix1
  P "Fix: tighten"
  mark refit; P "Try: re-fit"
  mark save2
  P "Step: Save"; P "Save"
  shot "$R-save-needs-checks"
  P "Fix: record"
  take "Teach: example" pinch
  take "Teach: example" pinch
  take "Teach: near-miss" near-miss
  mark save3
  P "Step: Save"; P "Save"
  shot "$R-saved"
  P "Save: play"
  shot "$R-play"
  P "Done"
  shot "$R-done"
  mark close
  P "Close lab"
} 2>&1 | tee -a "$E/guided-flow.log"
# a step inside the block failed (it runs in a subshell, so rc can't carry out of it)
[[ -e "$E/FAILED" ]] && { echo "a drive step failed (see the log above)"; rc=1; }
# the lab exits by itself after Close lab (its own pid, recorded at start)
read -r LPID LST _ < "$RUNDIR/pids/lab"
gone=0
for _ in $(seq 1 50); do
  st=$(awk '{print $22}' "/proc/$LPID/stat" 2>/dev/null || true)
  [[ "$st" != "$LST" ]] && { gone=1; break; }
  sleep 0.1
done
echo "lab_exited=$gone" >> "$E/marks.txt"
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
lines = (E / "lab-before-down.log").read_text(errors="replace").splitlines()
actions = (E / "actions.log").read_text(errors="replace")
marks, exited = {}, False
for l in (E / "marks.txt").read_text().splitlines():
    if l.startswith("lab_exited="): exited = l.endswith("=1"); continue
    _, name, n = l.split(); marks[name] = int(n)
def events(a, b=None, kind=None):
    out = []
    for l in lines[marks[a]: marks[b] if b else None]:
        m = re.search(r"LAB_EVENT (\{.*\})", l)
        if m:
            d = json.loads(m.group(1))
            if kind is None or d.get("event") == kind:
                out.append(d)
    return out
roles = [d["detail"]["role"] for d in events("teach", "try", "guided_take")]
saves = [d["detail"]["outcome"] for d in events("save1", None, "save")]
hits = lambda a, b: len(events(a, b, "try_hit"))
# the demo ghost: on while picking, off within a second of every recording start, never on
# while a take records (log); and visibly drawn in the stage (ice pixels) only when on
ts = lambda l: float(re.search(r"T\d\d:(\d\d):(\d\d\.\d+)", l).group(2)) + 60 * float(re.search(r"T\d\d:(\d\d):", l).group(1))
demo_on, rec, begin_t, demo_ok, first_on = False, False, None, True, None
for l in lines:
    if 'UI_DEMO "' in l:
        demo_on = l.rstrip().endswith(" on")
        if demo_on and first_on is None: first_on = l
        if demo_on and rec: demo_ok = False
        if not demo_on and rec and begin_t is not None and ts(l) - begin_t > 1.0: demo_ok = False
    elif '"event":"take_begin"' in l:
        rec, begin_t = True, ts(l)
        if not demo_on: begin_t = None
    elif '"event":"take_sealed"' in l:
        rec = False
from PIL import Image
def ice(name):
    hits = sorted(E.glob(f"*-{name}.png"))
    if not hits: return -1
    im = Image.open(hits[-1]).convert("RGB")
    w, h = im.size
    n = 0
    for y in range(int(h * 0.64), h, 2):
        for x in range(int(w * 0.30), int(w * 0.70), 2):
            r, g, b = im.getpixel((x, y))
            n += b > 170 and b > r + 70 and g > 110
    return n
import os
R = os.environ.get("GUIDED_ROUND", "g")
ice_pick, ice_rec = ice(f"{R}-pick"), ice(f"{R}-recording")
checks = {
    "demo ghost: shown on Pick (log)": first_on is not None and "index_pinch" in first_on,
    "demo ghost: off within 1 s of every recording start, never on while recording (log)": demo_ok,
    f"demo ghost: drawn in the stage on Pick ({ice_pick} ice px) and gone while recording ({ice_rec})": ice_pick > 4 * max(ice_rec, 50),
    "six guided takes split fit,fit,fit then check,check,check at record time": roles == ["fit", "fit", "fit", "check", "check", "check"],
    "auto-fit ran after the third take, with no Fit button": bool(events("fitted", "try", "fit")) and "\"Fit\"" not in actions,
    "Try: the fitted draft ignored the near-miss": hits("nm1", "pin1") == 0,
    "Try: the fitted draft caught the pinch live": hits("pin1", "dial") >= 1,
    "dial nudge pinned the band": bool(events("dial", "nm2", "pinned")),
    "Try: after the nudge the SAME near-miss is caught (detection updated live)": hits("nm2", "save1") >= 1,
    "Save 1 refused in plain words with a tighten fix": len(saves) >= 1 and "Problem" in saves[0] and "Tighten" in saves[0],
    "Fix: tighten applied": bool(events("fix1", "refit", "save_fix")),
    "Try: re-fit unpinned": bool(events("refit", "save2", "refit")),
    "Save 2 asked for fresh check takes (spent checks never re-used)": len(saves) >= 2 and "RecordChecks" in saves[1],
    "Save 3 saved and activated": len(saves) >= 3 and "Saved" in saves[2] and bool(events("save3", "close", "activate")),
    "no expert pipeline button was used": not re.search(r'press "(Fit|Validate|Commit|Activate \(all apps\)|Confirm labels)"', actions),
    "no pointer click anywhere (hand only)": not re.search(r"^\S+ (click|press|turn|drag|circle|mouse) ", actions, re.M),
    "Close lab: logged closed and the lab process exited": bool(events("close", None, "closed")) and exited,
}
(E / "guided-flow-summary.json").write_text(json.dumps({"checks": checks, "roles": roles, "saves": saves, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "guided-flow rc=$rc evidence=$E"
exit "$rc"
