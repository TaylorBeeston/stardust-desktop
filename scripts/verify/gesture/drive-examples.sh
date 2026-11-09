#!/usr/bin/env bash
# The stardust-gestures examples, run as real clients on a private renderer (SYNTHETIC sim
# hand): examples/gesture_element.rs (asteroids `Gesture` element) and
# examples/queue_recognizer.rs (plain molecules InputQueue + GestureRecognizer). Both sit on
# the sim hand's zone next to the lab and the demo; one pinch and one palm-up hold must reach
# each example, unchanged by the other consumers (nobody captures).
# Build first: cargo build --offline --release -p stardust-gestures --examples
# Usage: scripts/verify/gesture/drive-examples.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
rc=0
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" example gesture_element || rc=1
  "$H" example queue_recognizer || rc=1
  "$H" hands play rest; "$H" hands play pinch; sleep 1
  "$H" hands play rest; "$H" hands play palm-up-hold; sleep 1
  "$H" shot examples >/dev/null
} 2>&1 | tee -a "$E/examples.log"
for n in gesture_element queue_recognizer demo lab; do
  f="$RUNDIR/logs/example-$n.log"; [[ $n == demo || $n == lab ]] && f="$RUNDIR/logs/$n.log"
  cp "$f" "$E/$n-before-down.log" 2>/dev/null || true
done
python3 -I - "$E" <<'PY' || rc=1
import re, sys
from pathlib import Path
E = Path(sys.argv[1])
el = (E / "gesture_element-before-down.log").read_text(errors="replace")
qr = (E / "queue_recognizer-before-down.log").read_text(errors="replace")
demo = (E / "demo-before-down.log").read_text(errors="replace")
checks = {
    "element example started on the starter profile": "EXAMPLE_EVENT profile starter" in el,
    "element example counted exactly one pinch": len(re.findall(r"EXAMPLE_EVENT pinch completed \(total \d+", el)) == 1 and "total 1," in el,
    "element example ignores palm-up (it asked for index_pinch only)": "palm_up" not in el.split("EXAMPLE_EVENT profile", 1)[1],
    "queue example started on the starter profile": "EXAMPLE_EVENT profile starter" in qr,
    "queue example recognised the pinch": len(re.findall(r"EXAMPLE_EVENT index_pinch completed", qr)) == 1,
    "queue example recognised the palm-up hold": len(re.findall(r"EXAMPLE_EVENT palm_up_hold completed", qr)) == 1,
    "the demo still recognised the same pinch (no consumer captured it)": bool(re.search(r'"gesture":"index_pinch"[^}]*"transition":"completed"', demo)),
    "no example logged an error or warning": not re.search(r"\b(ERROR|WARN)\b", el + qr),
}
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
(E / "examples-summary.json").write_text(__import__("json").dumps({"checks": checks, "passed": all(checks.values())}, indent=1) + "\n")
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "examples rc=$rc evidence=$E"
exit "$rc"
