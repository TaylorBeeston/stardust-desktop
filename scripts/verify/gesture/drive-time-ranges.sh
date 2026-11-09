#!/usr/bin/env bash
# Time-range labels through the real lab UI (private instance), SYNTHETIC sim hand:
#   held-out take with three pinches -> "Suggest ranges" (ModelSuggested) -> trim the first
#   range start with the "Range start" dial -> "Confirm labels" (UserConfirmed, trimmed) ->
#   other held-out takes -> "Validate": episodes = ranges, latency from range start.
# Usage: scripts/verify/gesture/drive-time-ranges.sh   (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
rec() { "$H" press "$1"; "$H" hands play "$2"; "$H" press "Stop take"; }
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  "$H" shot before >/dev/null
  rec "Rec held-out pinch" pinch-x3
  "$H" press "Suggest ranges"; sleep 1; "$H" shot ranges-suggested >/dev/null
  "$H" turn "Range start" -72; sleep 1; "$H" shot range-trimmed >/dev/null
  "$H" press "Next range"
  "$H" turn "Range end" 72; sleep 1; "$H" shot range2-trimmed >/dev/null
  "$H" press "Confirm labels"
  rec "Rec held-out pinch" pinch
  rec "Rec held-out negative" near-miss
  "$H" press "Confirm labels"
  "$H" press "Validate"; sleep 1; "$H" shot validated >/dev/null
  "$H" lab inspect > "$E/inspect-final.json"
  "$H" lab replay > "$E/replay.jsonl"; echo "replay_exit=$?" > "$E/replay-exit.txt"
} 2>&1 | tee -a "$E/ranges.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"
cp -a "$RUNDIR/data" "$E/data-before-down"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
sug = [e["detail"] for e in ev if e["event"] == "ranges_suggested"]
dials = [e for e in ev if e.get("event") == "dial" and e.get("id") == "range.start_ms"]
end_dials = [e for e in ev if e.get("event") == "dial" and e.get("id") == "range.end_ms"]
sel = [e["detail"] for e in ev if e["event"] == "range_selected"]
conf = [e["detail"] for e in ev if e["event"] == "labels_confirmed" and e["detail"].get("ranges")]
vals = [e["detail"] for e in ev if e["event"] == "validate"]
take = sug[0]["take"] if sug else None
revs = sorted((E / "data-before-down" / "annotations" / take).glob("*.json")) if take else []
anns = [json.loads(p.read_text()) for p in revs]
rep = json.loads((E / "data-before-down" / "reports" / vals[-1]["report_file"]).read_text()) if vals else {}
g = rep.get("per_gesture", {}).get("index_pinch", {})
replay = [json.loads(l) for l in (E / "replay.jsonl").read_text().splitlines() if l.strip()]
trim = round(dials[-1]["display_ms"]) if dials else None
trim2 = round(end_dials[-1]["display_ms"]) if end_dials else None
checks = {
    "three ranges suggested (typed ModelSuggested)": bool(sug) and len(sug[0]["ranges"]) == 3 and any(a["origin"]["kind"] == "model_suggested" for a in anns),
    "range start dial turned through the UI": bool(dials) and trim is not None and trim > 0,
    "confirmed revision stores the person's trim": bool(anns) and anns[-1]["origin"]["kind"] == "user_confirmed" and anns[-1]["intervals"][0]["start_ns"] - sug[0]["ranges"][0]["start_ns"] == trim * 1_000_000 and len(anns[-1]["intervals"]) == 3,
    "suggestion kept in label history": len(anns) >= 3,
    "Next range selected range 2": any(x.get("selected") == 1 for x in sel),
    "range 2 end trimmed by its own dial value": trim2 is not None and trim2 < 0 and bool(anns) and anns[-1]["intervals"][1]["end_ns"] - sug[0]["ranges"][1]["end_ns"] == trim2 * 1_000_000 and anns[-1]["intervals"][0]["end_ns"] == sug[0]["ranges"][0]["end_ns"],
    "validation passed with 3 range episodes": bool(vals) and vals[-1]["verdict"]["kind"] == "passed" and g.get("range_episodes") == 3 and g.get("duplicate_completions") == 0,
    "latency reported per episode": len(g.get("latency_ms", [])) == 3 and any("onset latency" in n for n in rep.get("notes", [])),
    "replay equal": len(replay) == 3 and all(r.get("equal") for r in replay),
}
(E / "ranges-summary.json").write_text(json.dumps({"checks": checks, "trim_ms": trim, "trim2_end_ms": trim2, "latency_ms": g.get("latency_ms"), "intervals": anns[-1]["intervals"] if anns else None, "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
print("trim", trim, "trim2_end", trim2, "latency", g.get("latency_ms"))
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
[[ -f "$E/ranges-summary.json" ]] || rc=1
echo "ranges rc=$rc evidence=$E"
exit "$rc"
