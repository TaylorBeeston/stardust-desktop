#!/usr/bin/env bash
# Hero frames of the Gesture Lab for design review (private instance, real renderer).
#   default (milestone 7 guided flow): overview (Pick + demo ghost) -> demo ghost (palm-up,
#     open hand) -> guided step (recording) -> teach chips -> ghost alignment -> fit review
#     (Try, caught) -> save problem -> activated (Saved) -> play -> done -> inspector
#   --m6      the milestone-6 rail build (expert ids on the panel): overview -> guided step ->
#             ghost alignment -> fit review -> validated -> activated -> inspector
#   --before  the pre-milestone-6 lab: as --m6 but no Inspector toggle, so that frame is skipped
# Usage: scripts/verify/gesture/drive-hero-shots.sh [--m6|--before]
# Prints the evidence dir; frames are <evidence>/NN-hero-<name>.png.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
BEFORE=0; M7=1
[[ "${1:-}" == --before ]] && { BEFORE=1; M7=0; }
[[ "${1:-}" == --m6 ]] && M7=0
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
m7() {
  local P="$H press"
  take() { $P "$1" || touch "$E/FAILED"; "$H" hands play "$2" || touch "$E/FAILED"; $P "Stop take" || touch "$E/FAILED"; }
  sleep 1.5; "$H" shot hero-overview >/dev/null || touch "$E/FAILED"
  $P "Target: palm-up" || touch "$E/FAILED"; sleep 1.6
  "$H" shot hero-demo-ghost >/dev/null || touch "$E/FAILED"
  $P "Target: open hand" || touch "$E/FAILED"; sleep 0.9
  "$H" shot hero-demo-open-hand >/dev/null || touch "$E/FAILED"
  $P "Target: pinch" || touch "$E/FAILED"
  $P "Step: Teach" || touch "$E/FAILED"
  $P "Teach: example" || touch "$E/FAILED"; sleep 0.6
  "$H" shot hero-guided-step >/dev/null || touch "$E/FAILED"
  "$H" hands play pinch || touch "$E/FAILED"; $P "Stop take" || touch "$E/FAILED"
  take "Teach: example" pinch; take "Teach: near-miss" near-miss
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  "$H" shot hero-teach-chips >/dev/null || touch "$E/FAILED"
  # the line-up ghost (Inspector) still exists; the demo steps aside while it shows
  $P "Ghost guidance" || touch "$E/FAILED"; $P "Inspector" || touch "$E/FAILED"
  "$H" hands play near-miss || touch "$E/FAILED"
  "$H" hands nudge 0.008 -0.006 0.01 >/dev/null || touch "$E/FAILED"
  sleep 0.6
  "$H" shot hero-ghost-alignment >/dev/null || touch "$E/FAILED"
  "$H" hands home >/dev/null || touch "$E/FAILED"
  $P "Ghost guidance" || touch "$E/FAILED"; $P "Ghost guidance" || touch "$E/FAILED"; $P "Inspector" || touch "$E/FAILED"
  $P "Step: Try" || touch "$E/FAILED"
  "$H" hands play pinch || touch "$E/FAILED"; sleep 0.1
  "$H" shot hero-fit-review >/dev/null || touch "$E/FAILED"
  "$H" turn "Pinch enter" -720 || touch "$E/FAILED"
  $P "Step: Save" || touch "$E/FAILED"; $P "Save" || touch "$E/FAILED"; sleep 0.4
  "$H" shot hero-save-problem >/dev/null || touch "$E/FAILED"
  # whichever fix Save offers (a loaded host can also make a too-loose band miss a pinch)
  fix=$("$H" controls | python3 -I -c 'import json,sys; d=json.load(sys.stdin); print(next((c["id"] for c in d["shown"]["controls"] if c["id"].startswith("Fix: ")), ""))')
  [[ -n "$fix" ]] && { $P "$fix" || touch "$E/FAILED"; } || touch "$E/FAILED"
  $P "Try: re-fit" || touch "$E/FAILED"
  take "Teach: example" pinch; take "Teach: example" pinch; take "Teach: near-miss" near-miss
  $P "Step: Save" || touch "$E/FAILED"
  # the celebration lasts 1.6 s from the press: shoot inside it
  $P "Save" || touch "$E/FAILED"; sleep 0.25
  "$H" shot hero-activated >/dev/null || touch "$E/FAILED"
  $P "Save: play" || touch "$E/FAILED"; sleep 0.6
  "$H" shot hero-play >/dev/null || touch "$E/FAILED"
  $P "Done" || touch "$E/FAILED"; sleep 0.6
  "$H" shot hero-done >/dev/null || touch "$E/FAILED"
  $P "Done: back" || touch "$E/FAILED"
  $P "Inspector" || touch "$E/FAILED"; sleep 1
  "$H" shot hero-inspector >/dev/null || touch "$E/FAILED"
  "$H" lab inspect > "$E/inspect-final.json"
}
{
  "$H" doctor > "$E/doctor.txt" || touch "$E/FAILED"
  if [[ $M7 == 1 ]]; then m7; else
  sleep 1.5; "$H" shot hero-overview >/dev/null || touch "$E/FAILED"
  "$H" press "Rec fit pinch" || touch "$E/FAILED"; sleep 0.6
  "$H" shot hero-guided-step >/dev/null || touch "$E/FAILED"
  "$H" hands play pinch || touch "$E/FAILED"; "$H" press "Stop take" || touch "$E/FAILED"
  "$H" press "Confirm labels" || touch "$E/FAILED"
  "$H" press "Ghost guidance" || touch "$E/FAILED"
  # hold the hand slightly open and a few cm off the ghost, so the frame shows lining up
  # (the old build has no nudge and draws its ghost beside the hand anyway)
  "$H" hands play near-miss || touch "$E/FAILED"
  [[ $BEFORE == 0 ]] && { "$H" hands nudge 0.008 -0.006 0.01 >/dev/null || touch "$E/FAILED"; }
  sleep 0.6
  "$H" shot hero-ghost-alignment >/dev/null || touch "$E/FAILED"
  "$H" hands home >/dev/null || touch "$E/FAILED"
  "$H" press "Rec fit pinch" || touch "$E/FAILED"; "$H" hands play pinch || touch "$E/FAILED"; "$H" press "Stop take" || touch "$E/FAILED"
  "$H" press "Ghost guidance" || touch "$E/FAILED"; "$H" press "Ghost guidance" || touch "$E/FAILED"
  for k in "fit negative:near-miss" "held-out pinch:pinch" "held-out pinch:pinch" "held-out negative:near-miss"; do
    "$H" press "Rec ${k%%:*}" || touch "$E/FAILED"; "$H" hands play "${k##*:}" || touch "$E/FAILED"; "$H" press "Stop take" || touch "$E/FAILED"
  done
  "$H" press "Confirm labels" || touch "$E/FAILED"
  "$H" press "Fit" || touch "$E/FAILED"; sleep 1
  "$H" shot hero-fit-review >/dev/null || touch "$E/FAILED"
  # the celebration lasts 1.6 s from the press: shoot inside it
  "$H" press "Validate" || touch "$E/FAILED"; sleep 0.25
  "$H" shot hero-validated >/dev/null || touch "$E/FAILED"
  "$H" press "Commit" || touch "$E/FAILED"; "$H" press "Activate (all apps)" || touch "$E/FAILED"; sleep 0.25
  "$H" shot hero-activated >/dev/null || touch "$E/FAILED"
  if [[ $BEFORE == 0 ]]; then
    "$H" press "Inspector" || touch "$E/FAILED"; sleep 1
    "$H" shot hero-inspector >/dev/null || touch "$E/FAILED"
  fi
  "$H" lab inspect > "$E/inspect-final.json"
  fi
} 2>&1 | tee -a "$E/hero.log"
# a step inside the block failed (it runs in a subshell, so rc can't carry out of it)
[[ -e "$E/FAILED" ]] && { echo "a drive step failed (see the log above)"; rc=1; }
"$H" down || rc=1
echo "hero rc=$rc evidence=$E"
exit "$rc"
