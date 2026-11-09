#!/usr/bin/env bash
# Observe-only A/B through the real UI: the same drive against two server binaries.
#
#   scripts/verify/gesture/drive-observe-only-ab.sh <server-binary> <label> <expect: honoured|stock>
#
# Drive (all real XTEST pointer input on the server's flatscreen MousePointer, which is a
# SERVER-side input method, so it uses the server's dispatch code under test):
#   1. hide the sim hand (it is a client-side molecules method that ignores the marker)
#   2. hover the demo's Gesture zone       -> detection from the order the pointer delivers
#   3. press+hold on the demo capture pad  -> the pad captures the pointer
#   4. move (still holding) over the zone  -> does the observer still receive input?
#   5. release, show the sim hand          -> a non-honouring method reaches the global field
# Exit 0 only if the observed behaviour matches <expect> and cleanup proved live invariance.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
BIN="$1" LABEL="$2" EXPECT="$3"
GESTURE_SERVER_BIN="$BIN" "$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
echo "variant=$LABEL expect=$EXPECT server=$BIN" | tee "$E/ab-variant.txt"
rc=0
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" hands hide
  "$H" mouse move "gesture zone"; sleep 1.5
  "$H" shot hover-zone >/dev/null
  "$H" mouse down "capture pad"; sleep 1.0
  "$H" mouse move "gesture zone"; sleep 1.5
  "$H" shot captured-pointer-over-zone >/dev/null
  "$H" mouse up "gesture zone"; sleep 1.0
  "$H" hands show; "$H" hands play rest; sleep 1.0
  "$H" shot sim-hand-back >/dev/null
} 2>&1 | tee -a "$E/ab.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/demo.log" "$E/demo-before-down.log"
python3 -I - "$E" "$EXPECT" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E, expect = Path(sys.argv[1]), sys.argv[2]
from datetime import datetime
ANSI = re.compile(r"\x1b\[[0-9;]*m")
ev = []
for line in (E / "demo-before-down.log").read_text(errors="replace").splitlines():
    line = ANSI.sub("", line)
    m = re.match(r"(\S+Z) .*DEMO_EVENT (\{.*\})", line)
    if m:
        ts = datetime.fromisoformat(m.group(1).replace("Z", "+00:00")).timestamp()
        ev.append((ts, json.loads(m.group(2))))
cap_on = next((t for t, e in ev if e["event"] == "capture_pad" and e["detail"]["captured"]), None)
cap_off = next((t for t, e in ev if cap_on is not None and t > cap_on and e["event"] == "capture_pad" and not e["detail"]["captured"]), None)
# state while the capture is held: the last stats line logged at least 0.3 s before release
# (the release frame itself also logs the element's new stats before the pad's release line)
mid = (cap_off - 0.3) if cap_off else None
stats_at_capture = None
if mid is not None:
    for t, e in ev:
        if e["event"] == "stats" and t <= mid:
            stats_at_capture = e["detail"]
pad_orders = [e["detail"] for _, e in ev if e["event"] == "capture_pad_order"]
scopes = [e["detail"] for _, e in ev if e["event"] == "scope"]
went_global = any(s["global"] for s in scopes)
after_global = [s for s in scopes[[s["global"] for s in scopes].index(True) + 1:]] if went_global else []
# the pointer is held over the gesture zone during the capture window
observer_fed_during_capture = bool(stats_at_capture) and (stats_at_capture["local_pointer_methods"] + stats_at_capture["global_pointer_methods"]) > 0
checks = {"pad captured the pointer": cap_on is not None}
if expect == "honoured":
    checks["global observation lit up (pointer delivered unranked)"] = went_global
    checks["observer kept receiving during the pad's capture"] = observer_fed_during_capture
    # recorded for consistency only: with the pointer's ranking a ranked enclosing field would
    # also sort after the pad, so this does not discriminate (server test proves ranking)
    checks["pad receives order 0 (consistency, non-discriminating)"] = any(p["order"] == 0 for p in pad_orders)
    checks["non-honouring sim hand tore the global field down"] = any((not s["global"]) and "does not honour" in s["text"] for s in after_global)
else:
    checks["never went global"] = not went_global
    checks["observer cut off during the pad's capture (stock exclusivity)"] = cap_on is not None and not observer_fed_during_capture
summary = {"expect": expect, "checks": checks, "passed": all(checks.values()), "capture_window_s": [cap_on, cap_off], "stats_at_capture": stats_at_capture, "scopes": scopes, "pad_orders": pad_orders[:6]}
(E / "ab-summary.json").write_text(json.dumps(summary, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if summary["passed"] else 1)
PY
"$H" down || rc=1
[[ -f "$E/ab-summary.json" ]] || rc=1
echo "ab $LABEL rc=$rc evidence=$E"
exit "$rc"
