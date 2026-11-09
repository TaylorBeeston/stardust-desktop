#!/usr/bin/env bash
# Ghost-hand guidance through the real lab UI (private instance):
#   natural fit pinch -> confirm -> "Ghost guidance" (personal) -> assisted fit take (ghost
#   drawn beside the hand) -> held-out take while guidance is on (ghost hidden, no cue) ->
#   "Ghost guidance" (generic) -> off. Proves cue provenance in take headers, the fade, and
#   (by pixel counts in the frames) that the ghost is drawn only when it should be.
# Usage: scripts/verify/gesture/drive-ghost-guidance.sh   (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" shot before >/dev/null
  "$H" press "Rec fit pinch"; "$H" hands play pinch; "$H" press "Stop take"
  "$H" press "Confirm labels"
  "$H" press "Ghost guidance"; sleep 1.5
  "$H" shot ghost-personal >/dev/null
  "$H" press "Rec fit pinch"; "$H" hands play pinch; "$H" press "Stop take"; sleep 1
  "$H" shot ghost-faded >/dev/null
  "$H" press "Rec held-out pinch"; sleep 1.5
  "$H" shot heldout-recording-no-ghost >/dev/null
  "$H" hands play pinch; "$H" press "Stop take"
  "$H" press "Ghost guidance"; sleep 1.5
  "$H" shot ghost-generic >/dev/null
  "$H" press "Ghost guidance"; sleep 1.5
  "$H" shot guidance-off >/dev/null
  "$H" lab inspect > "$E/inspect-final.json"
} 2>&1 | tee -a "$E/ghost.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
from PIL import Image
E = Path(sys.argv[1])
def magenta(name):
    p = next(E.glob(f"*-{name}.png"))
    im = Image.open(p).convert("RGB")
    px = im.get_flattened_data() if hasattr(im, "get_flattened_data") else im.getdata()
    return sum(1 for r, g, b in px if b > 200 and r > 150 and 60 < g < 190)
counts = {n: magenta(n) for n in ["before", "ghost-personal", "ghost-faded", "heldout-recording-no-ghost", "ghost-generic", "guidance-off"]}
takes = json.loads((E / "inspect-final.json").read_text())["takes"]
prompts = [t["prompt"] for t in takes]
cues = [t.get("cue") for t in takes]
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
guid = [e["detail"] for e in ev if e["event"] == "guidance"]
checks = {
    "no ghost before guidance": counts["before"] < 30,
    "personal ghost drawn": counts["ghost-personal"] > 150,
    "faded ghost still drawn (dimmer or equal)": 0 < counts["ghost-faded"] <= counts["ghost-personal"] * 1.2,
    "no ghost during held-out recording": counts["heldout-recording-no-ghost"] < 30,
    "generic ghost drawn": counts["ghost-generic"] > 150,
    "no ghost after switching off": counts["guidance-off"] < 30,
    "take prompts: natural, personal ghost, held-out no cue": prompts == ["natural_no_cue", "personal_ghost", "validation_no_cue"],
    "assisted take records personal cue provenance": bool(cues[1]) and cues[1]["source"]["kind"] == "personal" and cues[1]["source"]["take_id"] == takes[0]["take"] and cues[1]["opacity"] == 1.0,
    "held-out take has no cue": cues[2] is None,
    "guidance faded to 0.6 after the assisted take": any(g.get("after") == "assisted take" and abs(g["opacity"] - 0.6) < 1e-6 for g in guid),
    "generic mode was a labelled synthetic exemplar": any(g.get("mode") == "generic" and "synthetic" in json.dumps(g.get("source")) for g in guid),
}
(E / "ghost-summary.json").write_text(json.dumps({"checks": checks, "magenta_pixels": counts, "prompts": prompts, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
print("magenta pixels:", counts)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
[[ -f "$E/ghost-summary.json" ]] || rc=1
echo "ghost rc=$rc evidence=$E"
exit "$rc"
