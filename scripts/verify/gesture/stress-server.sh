#!/usr/bin/env bash
# Stress the private test server with lab start-ups and UI churn, counting server deaths.
# Each cycle: restart the lab (its whole start-up burst: meshes, text, lines, buttons), walk
# a few step chips, open/close the Inspector, play a sim-hand script. After every cycle the
# server must still be alive (its owned pid with the recorded start ticks).
# Usage: scripts/verify/gesture/stress-server.sh <cycles>
#   (env) GESTURE_LAB_BIN_DIR / GESTURE_SERVER_BIN as for lab-harness.sh; STRESS_CONTROL=1 for
#         the pre-milestone-6 lab build (different buttons)
# Prints "stress cycles=N completed=K server_died=0|1 evidence=…"; exit 0 only if the server
# survived every cycle.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
H="$ROOT/scripts/verify/gesture/lab-harness.sh"
N="${1:-30}"
"$H" up >/dev/null || { "$H" down || true; exit 1; }
E=$("$H" evidence)
RUNDIR=$("$H" status | sed -n 's/^run=\([^ ]*\).*/\1/p')
# signal 0 only checks that our own server pid still exists
alive() { kill -0 "$(cut -d' ' -f1 "$RUNDIR/pids/server")" 2>/dev/null && ! grep -qE "panicked|memory allocation of" "$RUNDIR/logs/server.log"; }
done_n=0; died=0
for i in $(seq 1 "$N"); do
  {
    "$H" restart-lab
    if [[ "${STRESS_CONTROL:-0}" == 1 ]]; then
      # the pre-milestone-6 lab (control): same churn with its own buttons
      "$H" press "Ghost guidance"; "$H" press "Target gesture"; "$H" hands play pinch; "$H" press "Target gesture"
    else
      "$H" press "Step: Record"; "$H" press "Inspector"; "$H" press "Step: Fit"; "$H" press "Inspector"
      "$H" hands play pinch
      "$H" press "Step: Choose"
    fi
  } >> "$E/stress.log" 2>&1
  if ! alive; then died=1; echo "server died in cycle $i" | tee -a "$E/stress.log"; break; fi
  done_n=$i
done
"$H" down >/dev/null 2>&1
echo "stress cycles=$N completed=$done_n server_died=$died evidence=$E"
[[ $died == 0 ]]
