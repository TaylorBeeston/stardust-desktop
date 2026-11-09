#!/usr/bin/env bash
# Take management through the real lab UI (private instance), SYNTHETIC sim hand:
#   4 fit takes, the last one mislabelled -> "Exclude last" -> Confirm -> Fit (excluded take
#   absent) -> 1 more negative, Confirm, Fit -> "Delete last take" is REFUSED (the fit used it)
#   -> 1 more negative -> "Delete last take" deletes it (files gone) -> "Export takes" ->
#   export verified against the data dir; replay of every remaining take equal.
# Usage: scripts/verify/gesture/drive-take-management.sh  (exit 0 only if every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
rec() { "$H" press "$1"; "$H" hands play "$2"; "$H" press "Stop take"; }
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  rec "Rec fit pinch" pinch
  rec "Rec fit pinch" pinch
  rec "Rec fit negative" near-miss
  rec "Rec fit pinch" near-miss
  "$H" press "Exclude last"; sleep 0.5; "$H" shot excluded >/dev/null
  "$H" press "Confirm labels"; "$H" press "Fit"
  rec "Rec fit negative" rest
  "$H" press "Confirm labels"; "$H" press "Fit"
  "$H" press "Delete last take"; sleep 0.5; "$H" shot delete-refused >/dev/null
  rec "Rec fit negative" rest
  "$H" press "Delete last take"; sleep 0.5; "$H" shot deleted >/dev/null
  "$H" press "Export takes"; sleep 1; "$H" shot exported >/dev/null
  "$H" lab inspect > "$E/inspect-final.json"
  "$H" lab replay > "$E/replay.jsonl"; echo "replay_exit=$?" > "$E/replay-exit.txt"
} 2>&1 | tee -a "$E/takes.log"
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log"; cp -a "$RUNDIR/data" "$E/data-before-down"
python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1]); D = E / "data-before-down"
ev = [json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", (E / "lab-before-down.log").read_text(errors="replace"))]
def of(kind): return [e["detail"] for e in ev if e["event"] == kind]
sealed = [d["take"] for d in of("take_sealed")]
excluded, refused, deleted, exported, fits = of("take_excluded"), of("take_delete_refused"), of("take_deleted"), of("takes_exported"), of("fit")
remaining = sorted(p.name for p in (D / "takes").iterdir() if (p / "seal.json").exists())
exp_dir = Path(exported[0]["dir"]) if exported else None
exp_dir = D / "exports" / exp_dir.name if exp_dir else None
manifest = json.loads((exp_dir / "export.json").read_text()) if exp_dir and (exp_dir / "export.json").exists() else {}
def seal(root, t): return json.loads((root / "takes" / t / "seal.json").read_text())
replay = [json.loads(l) for l in (E / "replay.jsonl").read_text().splitlines() if l.strip()]
first_fit_ids = {t["take_id"] for t in fits[0].get("per_take", [])} if fits else set()
checks = {
    "6 takes recorded through the UI": len(sealed) == 6,
    "Exclude last excluded take 4": bool(excluded) and excluded[0]["take"] == sealed[3],
    "the excluded take never reached the fit": bool(fits) and fits[0].get("outcome") == "candidate" and sealed[3] not in first_fit_ids and sealed[0] in first_fit_ids,
    "Delete refused for take 5 (a fit report names it)": bool(refused) and refused[0]["take"] == sealed[4] and len(refused[0].get("reports", [])) >= 1,
    "Delete removed take 6: raw data, labels and partition": bool(deleted) and deleted[0]["take"] == sealed[5] and not any((D / sub / sealed[5]).exists() for sub in ("takes", "annotations", "assignments")),
    "5 takes remain, take 5 among them": remaining == sorted(sealed[:5]),
    "export lists exactly the remaining takes": [t["take_id"] for t in manifest.get("takes", [])] == remaining,
    "exported takes match the originals (inputs hash) and keep the exclusion label": bool(manifest) and all(seal(exp_dir, t) == seal(D, t) for t in remaining) and any("Exclude" in (t.get("latest_label") or "") for t in manifest["takes"]),
    "replay of every remaining take equal": len(replay) == 5 and all(r.get("equal") for r in replay),
}
(E / "takes-summary.json").write_text(json.dumps({"checks": checks, "sealed": sealed, "remaining": remaining, "export": str(exp_dir), "passed": all(checks.values())}, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
PY
"$H" down || rc=1
echo "takes rc=$rc evidence=$E"
exit "$rc"
