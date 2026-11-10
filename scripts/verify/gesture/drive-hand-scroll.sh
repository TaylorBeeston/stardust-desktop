#!/usr/bin/env bash
# Hand scrolling through hand-ray locks (M11) with the SIMULATED HAND in a private real
# renderer. A stand-in desktop panel (examples/ray_panel: consumes the Pointer exactly like the
# cylinder panels: select/context buttons, the "scroll" datamap as wheel axis events) logs
# what a window would get. Proves, from the clients' own logs:
#   1. a quick still pinch is one left click (down/up after the release), no axis;
#   2. pinch-and-move scrolls: axis events reach the panel, natural direction (hand up =
#      positive), no button, and every notch hand-ray sent arrived exactly once;
#   3. still 600 ms then move is a click-drag: left down, motion, left up; no axis;
#   4. a long still pinch is a right click;
#   5. objects are unaffected: a far Grabbable and a 12 m catch-all (the bead's stand-in)
#      are still grabbed and moved by a pinch drag.
# Usage: scripts/verify/gesture/drive-hand-scroll.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
export GESTURE_NO_DEMO=1
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
RAYLOG="$RUNDIR/logs/client-ray.log"
PANELLOG="$RUNDIR/logs/client-panel.log"
fail() { touch "$E/FAILED"; }
mark() { echo "MARK $1 $(grep -c '' "$RAYLOG") $(grep -c '' "$PANELLOG" 2>/dev/null || echo 0)" >> "$E/marks.txt"; }
fresh_state() {
  local n0; n0=$(grep -c '' "$RAYLOG")
  for _ in $(seq 1 100); do
    local l; l=$(tail -n +$((n0 + 1)) "$RAYLOG" | grep 'RAY_STATE' | grep '"side":"right"' | tail -1)
    [[ -n "$l" ]] && { echo "${l#*RAY_STATE }"; return 0; }
    sleep 0.1
  done
  return 1
}
on_ray() { fresh_state | python3 -I -c 'import json,sys; d=json.loads(sys.stdin.read()); o,v=d["origin"],d["dir"]; t=float(sys.argv[1]); print(",".join(f"{o[i]+v[i]*t:.3f}" for i in range(3)))' "$1"; }
AWAY="0.45 -0.05 0.25"
{
  "$H" doctor > "$E/doctor.txt" || fail
  "$H" client ray hand-ray 'RAY_READY' || fail
  "$H" hands nudge $AWAY || fail
  sleep 1.5
  "$H" client panel examples/ray_panel 'RAY_PANEL.*ready' RAY_PANEL_POS="$(on_ray 1.0)" || fail
  sleep 1.5
  "$H" shot panel-hover >/dev/null || fail

  echo "== 1. quick pinch = click"
  mark click
  "$H" hands pinch on || fail; sleep 0.15
  "$H" hands pinch off || fail; sleep 0.6

  echo "== 2. pinch and move = scroll"
  mark scroll
  "$H" hands pinch on || fail
  "$H" hands glide 0.45 0.03 0.25 300 || fail   # 8 cm up in 300 ms
  sleep 0.3; "$H" shot scroll >/dev/null || fail
  "$H" hands pinch off || fail; sleep 0.5
  "$H" hands nudge $AWAY || fail; sleep 1.0

  echo "== 3. hold still, then move = click-drag"
  mark drag
  "$H" hands pinch on || fail; sleep 0.6
  "$H" hands glide 0.50 -0.05 0.25 300 || fail  # 5 cm right
  sleep 0.2
  "$H" hands pinch off || fail; sleep 0.5
  "$H" hands nudge $AWAY || fail; sleep 1.0

  echo "== 4. long still pinch = right click"
  mark right
  "$H" hands pinch on || fail; sleep 1.0
  "$H" hands pinch off || fail; sleep 0.6

  echo "== 5. objects still drag"
  "$H" client-stop panel
  sleep 0.5
  mark objects
  "$H" client far examples/ray_target 'RAY_TARGET.*ready' RAY_TARGET_POS="$(on_ray 0.9)" RAY_TARGET_ID=far >/dev/null || fail
  sleep 1.5
  "$H" hands pinch on || fail; sleep 0.2
  "$H" hands glide 0.35 0.05 0.25 900 || fail
  "$H" hands pinch off || fail; sleep 0.5
  "$H" client-stop far
  "$H" hands nudge $AWAY || fail; sleep 1.0
  "$H" client bead examples/ray_target 'RAY_TARGET.*ready' RAY_TARGET_POS=0,0,0 RAY_TARGET_ID=bead RAY_TARGET_SIZE=12 >/dev/null || fail
  sleep 1.5
  "$H" hands pinch on || fail; sleep 0.2
  "$H" hands glide 0.35 0.05 0.25 900 || fail
  "$H" hands pinch off || fail; sleep 0.5
  "$H" client-stop bead
  mark end
} 2>&1 | tee -a "$E/hand-scroll.log"
rc=0
[[ -e "$E/FAILED" ]] && { echo "a drive step failed (see the log above)"; rc=1; }
cp "$RAYLOG" "$E/ray-before-down.log"
for c in panel far bead; do cp "$RUNDIR/logs/client-$c.log" "$E/client-$c.log" 2>/dev/null || true; done
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
ray = (E / "ray-before-down.log").read_text(errors="replace").splitlines()
panel = (E / "client-panel.log").read_text(errors="replace").splitlines()
marks = {}
for l in (E / "marks.txt").read_text().splitlines():
    _, name, a, b = l.split(); marks[name] = (int(a), int(b))
def grab(lines, tag, a, b, k):
    out = []
    for l in lines[marks[a][k]:marks[b][k] if b in marks else None]:
        m = re.search(tag + r" (\{.*\})", l)
        if m: out.append(json.loads(m.group(1)))
    return out
def rev(a, b): return grab(ray, "RAY_EVENT", a, b, 0)
def scr(a, b): return grab(ray, "RAY_SCROLL", a, b, 0)
def pan(a, b): return grab(panel, "RAY_PANEL", a, b, 1)
def btn(p, name, state): return sum(1 for x in p if x["what"] == "button" and x["button"] == name and x["state"] == state)
def axes(p): return [x["notches"] for x in p if x["what"] == "axis"]
def kinds(r, k): return [e for e in r if e["event"] == k]
def target_log(n):
    p = E / f"client-{n}.log"
    return [json.loads(m.group(1)) for l in (p.read_text(errors="replace").splitlines() if p.exists() else []) if (m := re.search(r"RAY_TARGET (\{.*\})", l))]
def moved(n):
    t = target_log(n)
    r = [x["pos"] for x in t if x["what"] == "ready"]; s = [x["pos"] for x in t if x["what"] == "grab_stop"]
    return sum((a - b) ** 2 for a, b in zip(r[0], s[-1])) ** 0.5 if r and s else 0.0
c_r, c_p = rev("click", "scroll"), pan("click", "scroll")
s_r, s_p, s_sent = rev("scroll", "drag"), pan("scroll", "drag"), scr("scroll", "drag")
d_r, d_p = rev("drag", "right"), pan("drag", "right")
r_r, r_p = rev("right", "objects"), pan("right", "objects")
o_r = rev("objects", "end")
sent = [sum(x["notches"][0] for x in s_sent), sum(x["notches"][1] for x in s_sent)]
got = [sum(a[0] for a in axes(s_p)), sum(a[1] for a in axes(s_p))]
summary = {"click": c_r, "click_panel": c_p, "scroll": s_r, "scroll_panel": s_p, "scroll_sent": sent, "scroll_received": got,
           "drag": d_r, "drag_panel": d_p, "right": r_r, "right_panel": r_p, "objects": o_r,
           "far": target_log("far"), "bead": target_log("bead"), "far_moved_m": moved("far"), "bead_moved_m": moved("bead")}
checks = {
    "1. quick pinch: one left click on the panel (down + up), no axis, no right":
        [e["tap"] for e in kinds(c_r, "tap")] == ["Click"] and btn(c_p, "left", "down") == 1 and btn(c_p, "left", "up") == 1 and not axes(c_p) and btn(c_p, "right", "down") == 0,
    "2. pinch and move: classified a scroll, no tap": [e["gesture"] for e in kinds(s_r, "gesture")] == ["Scroll"] and not kinds(s_r, "tap"),
    "2. scroll reached the panel as axis events, natural direction (hand up = positive y)": len(axes(s_p)) >= 1 and got[1] > 0,
    "2. no button while scrolling": btn(s_p, "left", "down") == 0 and btn(s_p, "right", "down") == 0,
    "2. every notch sent arrived exactly once": sent == got and sent[1] > 0,
    "3. hold then move: classified a drag, no tap": [e["gesture"] for e in kinds(d_r, "gesture")] == ["Drag"] and not kinds(d_r, "tap"),
    "3. the drag held the left button (down then up) and sent no axis": btn(d_p, "left", "down") == 1 and btn(d_p, "left", "up") == 1 and not axes(d_p),
    "4. long still pinch: a right click (down + up), no left": [e["tap"] for e in kinds(r_r, "tap")] == ["RightClick"] and btn(r_p, "right", "down") == 1 and btn(r_p, "right", "up") == 1 and btn(r_p, "left", "down") == 0,
    "5. a far Grabbable is still grabbed, dragged >= 15 cm and let go": [x["what"] for x in target_log("far") if x["what"] != "moved"] == ["ready", "grab_start", "grab_stop"] and moved("far") >= 0.15,
    "5. the bead's stand-in (12 m catch-all) is still grabbed and moved": [x["what"] for x in target_log("bead") if x["what"] != "moved"][:3] == ["ready", "grab_start", "grab_stop"] and moved("bead") > 0.01,
}
(E / "hand-scroll-summary.json").write_text(json.dumps({"checks": checks, "detail": summary, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
print(f"scroll notches sent {sent} received {got}")
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "hand-scroll rc=$rc evidence=$E"
exit "$rc"
