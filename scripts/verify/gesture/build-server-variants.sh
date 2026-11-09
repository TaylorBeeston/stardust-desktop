#!/usr/bin/env bash
# Rebuild the two LOCAL verification server binaries from the current PR head:
#   observe-only-handlers-verify = roadie/observe-only-handlers + in-engine screenshot patch
#   observe-only-base-verify     = upstream base (2c22107) + the same patch   (control)
# Both -verify branches are recreated (git switch -C) every time, so they can never lag the
# PR branch. Never installs anything; outputs go to target/server-variants/ in this worktree.
# The server worktree is left on roadie/observe-only-handlers.
#
# Usage: scripts/verify/gesture/build-server-variants.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
W="${GESTURE_SERVER_WT:-/home/taylor/dev/open-source/stardustxr/repos/server-wt/observe-only-handlers}"
BASE="${GESTURE_SERVER_BASE:-2c221077ce866ed74f5307ce745e4241dd2fc66f}"
PATCH="$ROOT/staging/stardust-server-verify"
OUT="$ROOT/target/server-variants"
mkdir -p "$OUT"
[[ -z "$(git -C "$W" status --porcelain -- src)" ]] || { echo "server worktree has uncommitted src changes; commit or discard first" >&2; exit 1; }
build() {
  local branch="$1" from="$2" out="$3"
  git -C "$W" switch -q -C "$branch" "$from"
  git -C "$W" apply "$PATCH/server-verify.patch"
  cp "$PATCH/verify_shot.rs" "$W/src/bevy_int/verify_shot.rs"
  git -C "$W" add src
  git -C "$W" commit -q -m "verify-only: in-engine screenshots for local headless verification (NOT for upstream)"
  (cd "$W" && CARGO_TARGET_DIR="$W/target" cargo build --offline --release)
  cp "$W/target/release/stardust-xr-server" "$OUT/$out"
  echo "$out <- $(git -C "$W" rev-parse --short HEAD) (on $(git -C "$W" rev-parse --short "$from")) sha256=$(sha256sum < "$OUT/$out" | cut -c1-16)"
}
build roadie/observe-only-handlers-verify roadie/observe-only-handlers observe-only-handlers-verify
build roadie/observe-only-base-verify "$BASE" observe-only-base-verify
git -C "$W" switch -q roadie/observe-only-handlers
git -C "$W" merge-base --is-ancestor roadie/observe-only-handlers roadie/observe-only-handlers-verify \
  && echo "OK verify variant contains PR head $(git -C "$W" rev-parse --short roadie/observe-only-handlers)"
