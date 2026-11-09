#!/usr/bin/env bash
# Hero frames of the Gesture Lab for design review (private instance, real renderer):
#   overview -> guided step (recording) -> ghost alignment -> fit review -> validated
#   -> activated -> inspector open. The same button ids work on every build, so running this
#   on an old and a new build gives a like-for-like before/after set.
# Usage: scripts/verify/gesture/drive-hero-shots.sh [--before]
#   --before  the pre-milestone-6 lab: no Inspector toggle, so that frame is skipped
# Prints the evidence dir; frames are <evidence>/NN-hero-<name>.png.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
BEFORE=0; [[ "${1:-}" == --before ]] && BEFORE=1
"$H" up || { "$H" down || true; exit 1; }
E=$("$H" evidence)
rc=0
{
  "$H" doctor > "$E/doctor.txt" || rc=1
  sleep 1.5; "$H" shot hero-overview >/dev/null || rc=1
  "$H" press "Rec fit pinch" || rc=1; sleep 0.6
  "$H" shot hero-guided-step >/dev/null || rc=1
  "$H" hands play pinch || rc=1; "$H" press "Stop take" || rc=1
  "$H" press "Confirm labels" || rc=1
  "$H" press "Ghost guidance" || rc=1
  # hold the hand slightly open and a few cm off the ghost, so the frame shows lining up
  # (the old build has no nudge and draws its ghost beside the hand anyway)
  "$H" hands play near-miss || rc=1
  [[ $BEFORE == 0 ]] && { "$H" hands nudge 0.008 -0.006 0.01 >/dev/null || rc=1; }
  sleep 0.6
  "$H" shot hero-ghost-alignment >/dev/null || rc=1
  "$H" hands home >/dev/null || rc=1
  "$H" press "Rec fit pinch" || rc=1; "$H" hands play pinch || rc=1; "$H" press "Stop take" || rc=1
  "$H" press "Ghost guidance" || rc=1; "$H" press "Ghost guidance" || rc=1
  for k in "fit negative:near-miss" "held-out pinch:pinch" "held-out pinch:pinch" "held-out negative:near-miss"; do
    "$H" press "Rec ${k%%:*}" || rc=1; "$H" hands play "${k##*:}" || rc=1; "$H" press "Stop take" || rc=1
  done
  "$H" press "Confirm labels" || rc=1
  "$H" press "Fit" || rc=1; sleep 1
  "$H" shot hero-fit-review >/dev/null || rc=1
  # the celebration lasts 1.6 s from the press: shoot inside it
  "$H" press "Validate" || rc=1; sleep 0.25
  "$H" shot hero-validated >/dev/null || rc=1
  "$H" press "Commit" || rc=1; "$H" press "Activate (all apps)" || rc=1; sleep 0.25
  "$H" shot hero-activated >/dev/null || rc=1
  if [[ $BEFORE == 0 ]]; then
    "$H" press "Inspector" || rc=1; sleep 1
    "$H" shot hero-inspector >/dev/null || rc=1
  fi
  "$H" lab inspect > "$E/inspect-final.json"
} 2>&1 | tee -a "$E/hero.log"
"$H" down || rc=1
echo "hero rc=$rc evidence=$E"
exit "$rc"
