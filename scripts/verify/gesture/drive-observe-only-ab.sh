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
ev = [json.loads(m) for m in re.findall(r"DEMO_EVENT (\{.*\})", (E / "demo-before-down.log").read_text(errors="replace"))]
cap_on = next((i for i, e in enumerate(ev) if e["event"] == "capture_pad" and e["detail"]["captured"]), None)
cap_off = next((i for i, e in enumerate(ev) if cap_on is not None and i > cap_on and e["event"] == "capture_pad" and not e["detail"]["captured"]), len(ev))
before = [e["detail"] for e in ev[:cap_on] if e["event"] == "stats"] if cap_on is not None else []
during = [e["detail"] for e in ev[cap_on:cap_off] if e["event"] == "stats"] if cap_on is not None else []
stats_at_capture = (during[-1] if during else (before[-1] if before else None))
pad_orders = [e["detail"] for e in ev if e["event"] == "capture_pad_order"]
scopes = [e["detail"] for e in ev if e["event"] == "scope"]
went_global = any(s["global"] for s in scopes)
after_global = [s for s in scopes[[s["global"] for s in scopes].index(True) + 1:]] if went_global else []
observer_fed_during_capture = bool(stats_at_capture) and (stats_at_capture["local_methods"] + stats_at_capture["global_methods"]) > 0
checks = {"pad captured the pointer": cap_on is not None}
if expect == "honoured":
    checks["global observation lit up (pointer delivered unranked)"] = went_global
    checks["observer kept receiving during the pad's capture"] = observer_fed_during_capture
    checks["pad still ranked first (order 0) with observers present"] = any(p["order"] == 0 for p in pad_orders)
    checks["non-honouring sim hand tore the global field down"] = any((not s["global"]) and "does not honour" in s["text"] for s in after_global)
else:
    checks["never went global"] = not went_global
    checks["observer cut off during the pad's capture (stock exclusivity)"] = cap_on is not None and not observer_fed_during_capture
summary = {"expect": expect, "checks": checks, "passed": all(checks.values()), "stats_at_capture": stats_at_capture, "scopes": scopes, "pad_orders": pad_orders[:6]}
(E / "ab-summary.json").write_text(json.dumps(summary, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if summary["passed"] else 1)
PY
"$H" down || rc=1
[[ -f "$E/ab-summary.json" ]] || rc=1
echo "ab $LABEL rc=$rc evidence=$E"
exit "$rc"
