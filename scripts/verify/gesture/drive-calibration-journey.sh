#!/usr/bin/env bash
# One complete user journey through the real Gesture Lab UI in a private Stardust instance:
#   capture (fit + held-out, positives + negatives) -> review -> fit refused on unconfirmed
#   labels -> confirm -> fit -> validate -> commit -> dial edit -> validate -> commit -> undo
#   -> activate -> replay equality, with before/after screenshots and read-only profile
#   inspection. Every UI action is a real pointer click/drag on the server's flatscreen
#   MousePointer; every hand is the SYNTHETIC sim-hand input method routed by SUIS.
#
# Usage: scripts/verify/gesture/drive-calibration-journey.sh
# Exit 0 only if every check in <evidence>/journey-summary.json passed AND cleanup proved
# the live session unchanged. Evidence survives cleanup.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
fail() { echo "journey: $*" >&2; }

"$H" up || { fail "launch failed"; "$H" down || true; exit 1; }
E=$("$H" evidence)
step() { echo "== $*" | tee -a "$E/journey.log"; }
run() { "$@" 2>&1 | tee -a "$E/journey.log"; return "${PIPESTATUS[0]}"; }
rc=0
{
  step doctor;            run "$H" doctor > "$E/doctor.txt" || rc=1
  step before;            run "$H" shot before >/dev/null
                          run "$H" lab inspect > "$E/inspect-before.json"
  step "capture: 2 fit pinches, 1 fit near-miss negative, 2 held-out pinches, 1 held-out negative"
  i=0
  for k in "fit pinch:pinch" "fit pinch:pinch" "fit negative:near-miss" "held-out pinch:pinch" "held-out pinch:pinch" "held-out negative:near-miss"; do
    i=$((i+1)); b=${k%%:*}; s=${k##*:}
    run "$H" press "Rec $b" || rc=1
    run "$H" hands play "$s" || rc=1
    [[ $i == 1 ]] && run "$H" shot recording-first-take >/dev/null
    run "$H" press "Stop take" || rc=1
  done
  sleep 1
  step "review (labels still prompt-suggested)"; run "$H" shot review-unconfirmed >/dev/null
  step "fit before confirmation";   run "$H" press "Fit" || rc=1
  step "confirm labels";            run "$H" press "Confirm labels" || rc=1
  step "fit";                       run "$H" press "Fit" || rc=1; sleep 1; run "$H" shot fit-candidate >/dev/null
  step "validate";                  run "$H" press "Validate" || rc=1
  step "commit";                    run "$H" press "Commit" || rc=1; sleep 1; run "$H" shot committed-rev1 >/dev/null
                                    run "$H" lab inspect > "$E/inspect-after-commit.json"
  step "advanced dial: pinch enter, -90 deg (clockwise = +2.5 mm)"
                                    run "$H" turn "Pinch enter" -90 || rc=1; sleep 1; run "$H" shot dial-turned >/dev/null
  step "commit without revalidation (must be refused)"; run "$H" press "Commit" || rc=1
  step "validate rev2 candidate on already-viewed held-out takes (must not pass)"; run "$H" press "Validate" || rc=1
  step "record FRESH held-out takes for the new candidate"
  for k in "held-out pinch:pinch" "held-out pinch:pinch" "held-out negative:near-miss"; do
    b=${k%%:*}; s=${k##*:}
    run "$H" press "Rec $b" || rc=1; run "$H" hands play "$s" || rc=1; run "$H" press "Stop take" || rc=1
  done
  run "$H" press "Confirm labels" || rc=1
  step "validate + commit rev2";    run "$H" press "Validate" || rc=1; run "$H" press "Commit" || rc=1
  step "undo";                      run "$H" press "Undo" || rc=1
  step "activate HEAD machine-wide (shared ACTIVE record)"; run "$H" press "Activate (all apps)" || rc=1
  step "pinch under the activated profile"; run "$H" hands play rest || rc=1; run "$H" hands play pinch || rc=1
  sleep 1;                          run "$H" shot after-activate >/dev/null
  step "restart the lab process on the same data dir (reload from disk)"
                                    run "$H" restart-lab || rc=1
                                    run "$H" hands play rest || rc=1; run "$H" hands play pinch || rc=1
  sleep 1;                          run "$H" shot after >/dev/null
  step "read-only inspection + replay equality"
                                    run "$H" lab inspect > "$E/inspect-final.json"
  "$H" lab replay > "$E/replay.jsonl"; echo "replay_exit=$?" > "$E/replay-exit.txt"
}
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
cp "$RUNDIR/logs/lab.log" "$E/lab-before-down.log" 2>/dev/null || true
cp "$RUNDIR/logs/demo.log" "$E/demo-before-down.log" 2>/dev/null || true

python3 -I - "$E" <<'PY' || rc=1
import json, re, sys
from pathlib import Path
E = Path(sys.argv[1])
sessions = sorted(E.glob("lab-session-*.log"))
logs = [p.read_text(errors="replace") for p in sessions] + [(E / "lab-before-down.log").read_text(errors="replace")]
per_session = [[json.loads(m) for m in re.findall(r"LAB_EVENT (\{.*\})", l)] for l in logs]
events = [e for es in per_session for e in es]
def ev(name): return [e for e in events if e.get("event") == name]
inspect = json.loads((E / "inspect-final.json").read_text())
after_commit = json.loads((E / "inspect-after-commit.json").read_text())
before = json.loads((E / "inspect-before.json").read_text())
replay = [json.loads(l) for l in (E / "replay.jsonl").read_text().splitlines() if l.strip()]
hist = inspect["profile"]["history"]
fits = ev("fit")
checks = {}
def check(name, ok, detail=""):
    checks[name] = {"ok": bool(ok), "detail": detail}
check("empty start", before["profile"]["head"] == 0 and before["takes"] == [], f"head={before['profile']['head']} takes={len(before['takes'])}")
check("9 sealed takes", len(inspect["takes"]) == 9, str(len(inspect["takes"])))
syn = {"kind": "reported", "value": "gesture-sim-hands SYNTHETIC"}
check("every take declares the SYNTHETIC source", all(t.get("declared_source") == syn for t in inspect["takes"]), json.dumps([t.get("declared_source") for t in inspect["takes"]]))
check("fit refused on unconfirmed labels", len(fits) >= 1 and fits[0]["detail"]["outcome"] == "insufficient_evidence", json.dumps(fits[0]["detail"].get("reasons")) if fits else "no fit event")
check("labels human-confirmed", all(t.get("label_origin") == "user_confirmed" for t in inspect["takes"]), "")
check("fit produced explainable candidate", len(fits) >= 2 and fits[1]["detail"]["outcome"] == "candidate", json.dumps(fits[1]["detail"].get("changed")) if len(fits) > 1 else "")
vals = ev("validate")
kinds_v = [v["detail"]["verdict"]["kind"] for v in vals]
check("held-out validation passed", kinds_v.count("passed") == 2, json.dumps(kinds_v))
check("viewed held-out takes refused for the new candidate", "insufficient_evidence" in kinds_v[kinds_v.index("passed") + 1:], json.dumps(kinds_v))
check("commit -> rev1 persisted", after_commit["profile"]["head"] == 1 and len(after_commit["profile"]["history"]) == 1, json.dumps(after_commit["profile"]["history"]))
enter1 = after_commit["profile"]["history"][0]["changed_from_starter"].get("pose.index_pinch.gap.enter_m")
check("rev1 carries the fitted enter", enter1 is not None and fits and abs(enter1 - fits[1]["detail"]["changed"][0][2]) < 1e-9, f"rev1 enter={enter1}")
dials = [e for e in events if e.get("event") == "dial"]
check("dial edited draft through UI", len(dials) > 0, f"{len(dials)} dial events, last={dials[-1] if dials else None}")
commits = ev("commit")
check("two accepted commits", len(commits) == 2, json.dumps(commits))
kinds = [h["kind"]["kind"] for h in hist]
check("undo = new restore revision", inspect["profile"]["head"] == 3 and kinds == ["accepted_candidate", "accepted_candidate", "restore"] and hist[2]["kind"].get("restored_from") == 1, json.dumps(kinds))
check("rev3 values == rev1 values", hist[2]["definition_hash"] == hist[0]["definition_hash"], f"{hist[2]['definition_hash']} vs {hist[0]['definition_hash']}")
enter2 = hist[1]["changed_from_starter"].get("pose.index_pinch.gap.enter_m") if len(hist) > 1 else None
check("rev2 differs by the dial edit", enter2 is not None and enter1 is not None and enter2 > enter1, f"rev2 enter={enter2}")
act = inspect["profile"]["active"]
check("activation is separate and explicit", act is not None and act["revision"] == 3 and after_commit["profile"]["active"] is None, json.dumps(act))
check("every revision declares the SYNTHETIC source", all(h.get("declared_source") == syn for h in hist), json.dumps([h.get("declared_source") for h in hist]))
first = per_session[0]
ai = max((i for i, e in enumerate(first) if e.get("event") == "activate"), default=None)
post = [e.get("detail", {}) for e in first[ai + 1:]] if ai is not None else []
check("pinch completes after activation under rev3/epoch2", any(d.get("gesture") == "index_pinch" and d.get("transition") == "completed" and d.get("epoch") == 2 and d.get("profile_revision") == 3 for d in post if isinstance(d, dict)), json.dumps([d for d in post if isinstance(d, dict) and d.get("transition") == "completed"]))
second = per_session[-1]
opens = [e["detail"] for e in second if e.get("event") == "session_open"]
rev3 = hist[2]["definition_hash"] if len(hist) > 2 else None
stats2 = [e["detail"] for e in second if e.get("event") == "profile_status"]
check("reload after lab restart: HEAD 3, ACTIVE 3, draft = rev3", len(per_session) == 2 and opens and opens[0]["head"] == 3 and opens[0]["active"] == 3 and opens[0]["draft_hash"] == rev3, json.dumps(opens))
check("restarted lab's add-on recognizer reloaded rev3 from the shared file", any(d.get("revision") == 3 and d.get("definition_hash") == rev3 and d.get("engine_hash") == rev3 for d in stats2), json.dumps(stats2))
demo_log = (E / "demo-before-down.log").read_text(errors="replace")
demo = [json.loads(m) for m in re.findall(r"DEMO_EVENT (\{.*\})", demo_log)]
dprof = [d["detail"] for d in demo if d["event"] == "profile"]
check("separate demo app hot-reloaded rev3 (cross-process shared profile)", any(d.get("revision") == 3 for d in dprof), json.dumps(dprof))
dg = [d["detail"] for d in demo if d["event"] == "gesture" and d["detail"].get("transition") == "completed"]
check("demo Gesture element completed a pinch under rev3", any(g.get("gesture") == "index_pinch" and g.get("revision") == 3 for g in dg), json.dumps(dg[-3:]))
dscope = [d["detail"] for d in demo if d["event"] == "scope"]
check("demo stays app-local on this server/method (no global field)", dscope and not any(d.get("global") for d in dscope), json.dumps(dscope))
check("reloaded profile recognises a fresh pinch", any(e.get("event") == "preview_gesture" and e["detail"]["transition"] == "completed" and e["detail"]["profile_revision"] == 3 and e["detail"]["definition_hash"] == rev3 for e in second), "")
check("replay equals live for every take", len(replay) == 9 and all(r.get("equal") for r in replay), json.dumps([(r.get("take_id"), r.get("equal"), r.get("live_events")) for r in replay]))
check("replay exit 0", (E / "replay-exit.txt").read_text().strip() == "replay_exit=0")
summary = {"checks": checks, "passed": all(c["ok"] for c in checks.values())}
(E / "journey-summary.json").write_text(json.dumps(summary, indent=1) + "\n")
for k, v in checks.items():
    print(("PASS " if v["ok"] else "FAIL ") + k + ("  — " + v["detail"] if v["detail"] and not v["ok"] else ""))
sys.exit(0 if summary["passed"] else 1)
PY

"$H" down || rc=1
for f in journey-summary.json live-invariance.json before.png after.png; do
  ls "$E"/*"$f" >/dev/null 2>&1 || { fail "evidence $f missing after cleanup"; rc=1; }
done
echo "journey rc=$rc evidence=$E"
exit "$rc"
