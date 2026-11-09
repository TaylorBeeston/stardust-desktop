#!/usr/bin/env bash
# Ghost-hand guidance through the real lab UI (private instance):
#   natural fit pinch -> confirm -> "Ghost guidance" (personal) -> assisted fit take (ghost
#   pinned in the capture stage) -> held-out take while guidance is on (ghost hidden, no cue) ->
#   "Ghost guidance" (generic) -> off. Proves cue provenance in take headers, the fade, and
#   (by pixel counts in the frames) that the ghost is drawn only when it should be. The ghost
#   is pinned in the capture stage, so each frame is taken with the sim hand hidden: the
#   stage box then holds the ghost alone, compared against the no-ghost baseline frame.
# Usage: scripts/verify/gesture/drive-ghost-guidance.sh   (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  shot() { "$H" hands hide >/dev/null; sleep 0.8; "$H" shot "$1" >/dev/null; "$H" hands show >/dev/null; }
  # milestone 7: the lab opens on Pick, where the demo ghost (also ice) loops in the stage;
  # Try never shows it, so the ice-pixel counts below see only the line-up ghost
  "$H" press "Step: Try"
  shot before
  "$H" press "Rec fit pinch"; "$H" hands play pinch; "$H" press "Stop take"
  "$H" press "Confirm labels"
  "$H" press "Ghost guidance"; sleep 1.5
  shot ghost-personal
  "$H" press "Rec fit pinch"; "$H" hands play pinch; "$H" press "Stop take"; sleep 1
  shot ghost-faded
  "$H" press "Rec held-out pinch"; sleep 1.5
  shot heldout-recording-no-ghost
  "$H" hands play pinch; "$H" press "Stop take"
  "$H" press "Ghost guidance"; sleep 1.5
  shot ghost-generic
  "$H" press "Ghost guidance"; sleep 1.5
  shot guidance-off
  "$H" lab inspect > "$E/inspect-final.json"
} 2>&1 | tee -a "$E/ghost.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
from PIL import Image
E = Path(sys.argv[1])
box = [int(v) for v in re.search(r"UI_STAGE_BOX (\d+) (\d+) (\d+) (\d+)", (E / "lab-before-down.log").read_text(errors="replace")).groups()]
def ice(name):
    # the ghost is a translucent ICE silhouette pinned in the stage: count bright-ice pixels
    # inside the stage's projected box (the rest of the UI is outside the box)
    p = next(E.glob(f"*-{name}.png"))
    im = Image.open(p).convert("RGB").crop(tuple(box))
    px = im.get_flattened_data() if hasattr(im, "get_flattened_data") else im.getdata()
    return sum(1 for r, g, b in px if b > 150 and g > 105 and r < 150 and b > r + 50)
counts = {n: ice(n) for n in ["before", "ghost-personal", "ghost-faded", "heldout-recording-no-ghost", "ghost-generic", "guidance-off"]}
takes = json.loads((E / "inspect-final.json").read_text())["takes"]
prompts = [t["prompt"] for t in takes]
cues = [t.get("cue") for t in takes]
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
guid = [e["detail"] for e in ev if e["event"] == "guidance"]
base = counts["before"]
ghost = {k: v - base for k, v in counts.items()}
checks = {
    "no ghost before guidance (baseline: the stage's own ticks)": base < 600,
    "personal ghost drawn": ghost["ghost-personal"] > 150,
    "faded ghost still drawn (dimmer or equal)": 30 < ghost["ghost-faded"] <= ghost["ghost-personal"] * 1.2,
    "no ghost during held-out recording": abs(ghost["heldout-recording-no-ghost"]) < 30,
    "generic ghost drawn": ghost["ghost-generic"] > 150,
    "no ghost after switching off": abs(ghost["guidance-off"]) < 30,
    "take prompts: natural, personal ghost, held-out no cue": prompts == ["natural_no_cue", "personal_ghost", "validation_no_cue"],
    "assisted take records personal cue provenance": bool(cues[1]) and cues[1]["source"]["kind"] == "personal" and cues[1]["source"]["take_id"] == takes[0]["take"] and cues[1]["opacity"] == 1.0,
    "held-out take has no cue": cues[2] is None,
    "guidance faded to 0.6 after the assisted take": any(g.get("after") == "assisted take" and abs(g["opacity"] - 0.6) < 1e-6 for g in guid),
    "generic mode was a labelled synthetic exemplar": any(g.get("mode") == "generic" and "synthetic" in json.dumps(g.get("source")) for g in guid),
}
(E / "ghost-summary.json").write_text(json.dumps({"checks": checks, "ice_pixels_in_stage_box": counts, "ghost_pixels_over_baseline": ghost, "stage_box": box, "prompts": prompts, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
print("ghost pixels over baseline:", ghost)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
[[ -f "$E/ghost-summary.json" ]] || rc=1
echo "ghost rc=$rc evidence=$E"
exit "$rc"
