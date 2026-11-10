#!/usr/bin/env bash
# Distance pinch (M10) with the SIMULATED HAND in a private real renderer: the hand-ray client
# plus logging Grabbable test targets (examples/ray_target, the same asteroids Grabbable as
# protostar, the battery and the desk toys). Proves, from the clients' own logs:
#   A. a far pinch locks the target under the ray, drags it, and releases it (shoulder mode);
#   B. near reach wins: the ray hides and a near pinch never locks;
#   C. tracking loss counts as release (TrackingLost, target let go) and a hand that comes
#      back still pinched does not grab until a fresh pinch;
#   D. the live mode switch (hand-ray mode palm) changes the ray and a palm-mode pinch grabs;
#   E. (M10b) a fist during a far drag releases it (Suppressed) and the target is let go;
#   F. (M10b) quiet hover: the ray sends nothing to any app unless a pinch holds a lock;
#   G. (M10b) intent gate: a hand beside the head is disarmed (no ray) and its pinch is ignored;
#   H. (M10c) an armed ray with nothing under it is still drawn; a catch-all field (a 12 m box
#      standing in for the bead's 6 m sphere) is hovered, the ray stays drawn full length;
#   I. (M10c) every lock took its aim from the pinch onset (frozen before the fingers moved).
# The sim hand is moved clear of the lab's own fields first (they count as near reach).
# Usage: scripts/verify/gesture/drive-hand-ray.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
export GESTURE_NO_DEMO=1   # also for doctor (no demo is expected)
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
RAYLOG="$RUNDIR/logs/client-ray.log"
rc=0
fail() { touch "$E/FAILED"; }
mark() { echo "MARK $1 $(grep -c '' "$RAYLOG")" >> "$E/marks.txt"; }
# the right hand's next RAY_STATE after now (the ray as it is once the hand has settled)
fresh_state() {
  local n0; n0=$(grep -c '' "$RAYLOG")
  for _ in $(seq 1 100); do
    local l; l=$(tail -n +$((n0 + 1)) "$RAYLOG" | grep 'RAY_STATE' | grep '"side":"right"' | tail -1)
    [[ -n "$l" ]] && { echo "${l#*RAY_STATE }"; return 0; }
    sleep 0.1
  done
  return 1
}
# a point <dist> m along the current right-hand ray
on_ray() { fresh_state | python3 -I -c 'import json,sys; d=json.loads(sys.stdin.read()); o,v=d["origin"],d["dir"]; t=float(sys.argv[1]); print(",".join(f"{o[i]+v[i]*t:.3f}" for i in range(3)))' "$1"; }
# a point <dz> m in front (−Z) of the current pinch point
beside_hand() { fresh_state | python3 -I -c 'import json,sys; d=json.loads(sys.stdin.read()); o=d["origin"]; print(f"{o[0]:.3f},{o[1]:.3f},{o[2]-float(sys.argv[1]):.3f}")' "$1"; }
target() { "$H" client "$1" examples/ray_target 'RAY_TARGET.*ready' RAY_TARGET_POS="$2" RAY_TARGET_ID="$1" >/dev/null || fail; }
AWAY="0.45 -0.05 0.25"
{
  "$H" doctor > "$E/doctor.txt" || fail
  "$H" client ray hand-ray 'RAY_READY' || fail
  "$H" hands nudge $AWAY || fail
  sleep 1.5

  echo "== A. far pinch (shoulder mode)"
  mark far
  target far "$(on_ray 0.9)"
  sleep 1.5; "$H" shot far-hover >/dev/null || fail
  "$H" hands pinch on || fail; sleep 0.5
  "$H" hands glide 0.35 0.05 0.25 900 || fail
  "$H" shot far-drag >/dev/null || fail
  "$H" hands pinch off || fail; sleep 0.6
  "$H" client-stop far

  echo "== B. near reach wins"
  mark near
  target near "$(beside_hand 0.065)"
  sleep 1.5; "$H" shot near >/dev/null || fail
  "$H" hands pinch on || fail; sleep 0.6
  "$H" hands pinch off || fail; sleep 0.5
  "$H" client-stop near; sleep 1

  echo "== C. tracking loss"
  "$H" hands nudge $AWAY || fail; sleep 1.2
  mark loss
  target lost "$(on_ray 0.9)"
  sleep 1.5
  "$H" hands pinch on || fail; sleep 0.5
  "$H" hands glide 0.40 0.0 0.25 500 || fail
  "$H" hands hide || fail; sleep 1.0
  "$H" hands show || fail; sleep 1.5   # still pinched: must not grab
  mark rearm
  "$H" hands pinch off || fail; sleep 0.6
  "$H" hands pinch on || fail; sleep 0.6
  "$H" hands pinch off || fail; sleep 0.4
  "$H" client-stop lost

  echo "== D. live mode switch"
  "$H" hands nudge $AWAY || fail; sleep 1.0
  mark mode
  "$H" client-exec ray mode palm || fail
  for _ in $(seq 1 50); do tail -n +"$(sed -n 's/^MARK mode //p' "$E/marks.txt")" "$RAYLOG" | grep -q 'RAY_MODE palm' && break; sleep 0.1; done
  sleep 0.6
  target palm "$(on_ray 0.9)"
  sleep 1.5
  "$H" hands pinch on || fail; sleep 0.5
  "$H" hands glide 0.30 -0.05 0.25 700 || fail
  "$H" shot palm-drag >/dev/null || fail
  "$H" hands pinch off || fail; sleep 0.5
  "$H" client-exec ray mode shoulder || fail
  sleep 1.2
  "$H" client-stop palm

  echo "== E. a fist releases a far drag"
  "$H" hands nudge $AWAY || fail; sleep 1.0
  mark fist
  target fist "$(on_ray 0.9)"
  sleep 1.5
  "$H" hands pinch on || fail; sleep 0.5
  "$H" hands glide 0.40 0.0 0.25 500 || fail
  "$H" hands pose 0.015 -0.2 0.04 || fail; sleep 0.8   # close the pinch into a fist
  "$H" shot fist >/dev/null || fail
  "$H" hands pinch off || fail; sleep 0.5
  "$H" client-stop fist

  echo "== G. a hand at the head is disarmed"
  # pinch point ~(0.12, -0.05, -0.08) from the eye point: beside the head (scratching)
  mark gate
  "$H" hands nudge 0.16 0.18 0.43 || fail; sleep 1.0
  "$H" shot gate-at-head >/dev/null || fail
  "$H" hands pinch on || fail; sleep 0.6
  "$H" hands pinch off || fail; sleep 0.4
  "$H" hands nudge $AWAY || fail; sleep 1.0   # back in front: re-arms

  echo "== H. open space and a catch-all target"
  mark open
  sleep 1.2
  "$H" shot open-ray >/dev/null || fail
  mark catchall
  "$H" client catchall examples/ray_target 'RAY_TARGET.*ready' RAY_TARGET_POS=0,0,0 RAY_TARGET_ID=catchall RAY_TARGET_SIZE=12 >/dev/null || fail
  sleep 1.5
  "$H" shot catchall-ray >/dev/null || fail
  "$H" client-stop catchall
  mark end
} 2>&1 | tee -a "$E/hand-ray.log"
[[ -e "$E/FAILED" ]] && { echo "a drive step failed (see the log above)"; rc=1; }
cp "$RAYLOG" "$E/ray-before-down.log"
for t in far near lost palm fist; do cp "$RUNDIR/logs/client-$t.log" "$E/target-$t.log" 2>/dev/null || true; done
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
lines = (E / "ray-before-down.log").read_text(errors="replace").splitlines()
marks = {}
for l in (E / "marks.txt").read_text().splitlines():
    _, name, n = l.split(); marks[name] = int(n)
def ev(a, b):
    out = []
    for l in lines[marks[a]:marks[b]]:
        m = re.search(r"RAY_EVENT (\{.*\})", l)
        if m: out.append(json.loads(m.group(1)))
    return out
def kind(es, k): return [e for e in es if e["event"] == k]
def target(name):
    p = E / f"target-{name}.log"
    if not p.exists(): return []
    return [json.loads(m.group(1)) for l in p.read_text(errors="replace").splitlines() if (m := re.search(r"RAY_TARGET (\{.*\})", l))]
def moved(name):
    t = target(name)
    ready = [x["pos"] for x in t if x["what"] == "ready"]
    stop = [x["pos"] for x in t if x["what"] == "grab_stop"]
    if not ready or not stop: return 0.0
    return sum((a - b) ** 2 for a, b in zip(ready[0], stop[-1])) ** 0.5
def whats(name): return [x["what"] for x in target(name) if x["what"] != "moved"]
far, near, loss, rearm, mode, fist = ev("far", "near"), ev("near", "loss"), ev("loss", "rearm"), ev("rearm", "mode"), ev("mode", "fist"), ev("fist", "gate")
gate = ev("gate", "open")
def sts(a, b): return [json.loads(m.group(1)) for l in lines[marks[a]:marks[b]] if (m := re.search(r"RAY_STATE (\{.*\})", l))]
open_states, catch_states = sts("open", "catchall"), sts("catchall", "end")
all_locks = [json.loads(m.group(1)) for l in lines if (m := re.search(r"RAY_EVENT (\{.*\})", l)) and '"locked"' in l]
states = [json.loads(m.group(1)) for l in lines if (m := re.search(r"RAY_STATE (\{.*\})", l))]
gates = [json.loads(m.group(1)) for l in lines[marks["gate"]:marks["end"]] if (m := re.search(r"RAY_GATE (\{.*\})", l))]
mode_lines = [l for l in lines[marks["mode"]:marks["fist"]] if "RAY_MODE" in l]
summary = {
    "far_locks": kind(far, "locked"), "far_releases": kind(far, "released"), "far_moved_m": moved("far"),
    "near_events": near, "loss_events": loss, "rearm_events": rearm, "mode_events": mode,
    "palm_moved_m": moved("palm"), "lost_moved_m": moved("lost"), "mode_lines": mode_lines,
    "fist_events": fist, "fist_moved_m": moved("fist"), "gate_events": gate, "gate_lines": gates,
    "states_hover_sending": sum(1 for x in states if x.get("sending", 0) > 0 and x.get("role") not in ("locked", "release")), "states": len(states),
    "targets": {n: whats(n) for n in ["far", "near", "lost", "palm", "fist"]},
}
L = lambda es: kind(es, "locked")
R = lambda es: kind(es, "released")
checks = {
    "A. far pinch locked exactly one target (shoulder mode, head pose tracked)":
        len(L(far)) == 1 and L(far)[0]["mode"] == "shoulder" and L(far)[0]["head"] == "tracked",
    "A. the far target was grabbed, moved >= 15 cm and let go": whats("far") == ["ready", "grab_start", "grab_stop"] and moved("far") >= 0.15,
    "A. the lock ended as a plain release": [r["reason"] for r in R(far)] == ["Released"],
    "B. the ray hid for near reach before the pinch": any(e["event"] == "visibility" and not e["visible"] and e["why"] == "near" for e in near),
    "B. the near pinch was ignored (NearReach) and nothing locked":
        [e["reason"] for e in kind(near, "press_ignored")] == ["NearReach"] and not L(near),
    "B. the ray never sent a grab to the near target": "grab_start" not in whats("near"),
    "C. one lock, ended by TrackingLost": len(L(loss)) == 1 and [r["reason"] for r in R(loss)] == ["TrackingLost"],
    "C. the target was let go where the hand was last seen": whats("lost")[:3] == ["ready", "grab_start", "grab_stop"] and moved("lost") > 0.01,
    "C. back in view still pinched: no grab until a fresh pinch (exactly one lock after re-arming, then Released)":
        len(L(loss)) == 1 and len(L(rearm)) == 1 and [r["reason"] for r in R(rearm)] == ["Released"],
    "D. the mode file switched the live ray to palm and back": any("RAY_MODE palm" in l for l in mode_lines) and any("RAY_MODE shoulder" in l for l in mode_lines),
    "D. a palm-mode pinch locked (mode logged as palm) and moved the target":
        len(L(mode)) == 1 and L(mode)[0]["mode"] == "palm" and moved("palm") >= 0.05,
    "E. a fist during a far drag ended the lock as Suppressed": len(L(fist)) == 1 and [r["reason"] for r in R(fist)] == ["Suppressed"],
    "E. the fisted target was let go": whats("fist")[:3] == ["ready", "grab_start", "grab_stop"],
    "F. quiet hover: the ray sent to an app only for a lock, its release frame, or a catch-all hover": len(states) > 20 and all(x.get("sending", 0) == 0 or x.get("role") in ("locked", "release", "hover_catchall") for x in states),
    "H. armed with nothing under the ray: still drawn": any(x["armed"] and x["visible"] and x["hits"] == 0 for x in open_states),
    "H. a catch-all under the ray: drawn, hovered (sent unpressed), no compact hit": any(x["visible"] and x.get("role") == "hover_catchall" and x["sending"] >= 1 for x in catch_states),
    "I. every lock took its aim from the pinch onset": len(all_locks) >= 4 and all(e.get("aim_from") == "onset" for e in all_locks),
    "G. the hand beside the head disarmed the gate (near_head) and hid the ray": any(g["state"] == "near_head" for g in gates) and any(e["event"] == "visibility" and not e["visible"] and e["why"] == "disarmed" for e in gate),
    "G. its pinch was ignored (NotArmed) and nothing locked": [e["reason"] for e in kind(gate, "press_ignored")] == ["NotArmed"] and not L(gate),
    "G. back in front the gate re-armed": any(g["state"] == "armed" for g in gates),
    "M10b. every lock logged its aim correction": all("aim_correction_deg" in e for e in L(far) + L(loss) + L(rearm) + L(mode) + L(fist)),
}
(E / "hand-ray-summary.json").write_text(json.dumps({"checks": checks, "detail": summary, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "hand-ray rc=$rc evidence=$E"
exit "$rc"
