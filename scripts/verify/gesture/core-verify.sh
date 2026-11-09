#!/usr/bin/env bash
# Deterministic core + lab-domain verification (no renderer, no server, no network).
# Builds and tests in the private target dir, saves per-suite output as evidence, checks
# that tests left no scratch dirs, and proves live services/binaries unchanged.
#
# Usage: scripts/verify/gesture/core-verify.sh [cargo test filter]
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$ROOT"
E="$ROOT/.verify-evidence/gesture-core/$(date +%Y%m%d-%H%M%S)-$$"
mkdir -p "$E"
export CARGO_TARGET_DIR="$ROOT/target/gesture-verify"
python3 -I scripts/verify/gesture/live-snapshot.py snapshot "$E/live-before.json" >/dev/null
{ echo "git_head=$(git rev-parse HEAD)"; echo "git_dirty=$(git status --porcelain | wc -l)"; echo "cargo=$(cargo --version)"; echo "target=$CARGO_TARGET_DIR"; } > "$E/run.txt"
rc=0
for pkg in stardust-desktop-hand-gestures stardust-gestures gesture-lab; do
  cargo test --offline -p "$pkg" ${1:+"$1"} -- --test-threads=4 > "$E/test-$pkg.txt" 2>&1 || rc=1
  grep -E "^test |test result" "$E/test-$pkg.txt"
done
left=$(find "${TMPDIR:-/tmp}" -maxdepth 1 \( -name "gesture-lab-test-*" -o -name "stardust-gestures-test-*" \) 2>/dev/null | wc -l)
echo "leftover_test_dirs=$left" | tee -a "$E/run.txt"; [[ "$left" == 0 ]] || rc=1
python3 -I scripts/verify/gesture/live-snapshot.py snapshot "$E/live-after.json" >/dev/null
python3 -I scripts/verify/gesture/live-snapshot.py compare "$E/live-before.json" "$E/live-after.json" "$E/live-invariance.json" >/dev/null || rc=1
echo "core-verify rc=$rc evidence=$E"
exit "$rc"
