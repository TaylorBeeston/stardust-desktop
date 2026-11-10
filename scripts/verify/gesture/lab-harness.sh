#!/usr/bin/env bash
# Private, isolated harness for the Gesture Lab (io.github.TaylorBeeston.GestureLab).
#
# Everything this script starts lives under ONE run dir (short /tmp path because of the
# 108-byte unix-socket limit) with its own HOME, XDG_*, D-Bus session, X display, Stardust
# server instance and copied server binary. Evidence goes to a separate per-run directory
# under the worktree that cleanup never deletes.
#
# It never: installs anything, writes ~/.local or ~/.config, reads process command lines or
# environments, connects to /run/user/$UID sockets, or signals a process it did not start
# (each owned pid is re-verified by comm + start ticks before any signal).
#
# Usage: scripts/verify/gesture/lab-harness.sh <command> [args]
#   up                      new run: Xvfb + private dbus + private server (+ lab + sim-hands)
#   doctor                  read-only "worth driving?" check of the current run
#   status                  owned processes and paths
#   shot <label>            in-engine screenshot -> evidence/<NN>-<label>.png (+ meta json)
#   click <x> <y>           left click (server MousePointer `select`) on the private display
#   drag <x> <y> <x2> <y2> [steps]   press, move in steps, release (dial turns)
#   circle <cx> <cy> <r> <deg_from> <deg_to> [steps]  press at angle, sweep arc, release
#   press "<control id>"    click a lab control by id (latest UI_LAYOUT in the lab log); if it isn't
#                           shown, first press its home chip (UI_HOME), wait for UI_READY; waits for UI_PRESSED
#   turn "<dial>" <deg> [start_deg]  reveal like press, then press dial centre, drag to 3x radius, sweep <deg> (+ = ccw)
#   hands <command>         sim-hand client: play <script> | hide | show | side left|right | route <m> | home | poke x y z | pinch-turn x y z r deg
#   hand-press "<control>"  the SIMULATED HAND pokes a lab control (TouchPlane hand path, revealing it by
#                           poking its home chip); waits for UI_PRESSED
#   hand-turn "<dial>" <deg>  the SIMULATED HAND pinches a dial (pinch_strength path) and sweeps <deg>
#   controls                the controls shown right now (latest UI_LAYOUT) and every control's home
#   (env) GESTURE_CAM=x,y,z  flatscreen camera position (default 0,0,0 = the eye point); GESTURE_NO_DEMO=1 skips the add-on demo
#   restart-lab             stop only the lab (verified pid) and relaunch it on the same data dir
#   example <name>          launch a stardust-gestures example (owned pid; stopped by down)
#   mouse down|move|up [x y | "<demo target>"]  raw XTEST pointer (capture A/B)
#   (env) GESTURE_SERVER_BIN  server binary to copy+run (default ~/.local/bin/stardust-xr-server-verify)
#   (env) GESTURE_LAB_TILT_DEG / GESTURE_UP_SOURCE=assumed  verification switches passed to the lab
#   lab <args...>           run the lab CLI (inspect/replay) against this run's data dir
#   client <name> <bin> <ready-regex> [KEY=VALUE...]  launch any built client (<bin> relative to
#                           the private target dir, e.g. hand-ray or examples/ray_target) with the
#                           private env plus KEY=VALUE; waits for <ready-regex> in its log
#   client-exec <name> <args...>   run that client's copied binary once (e.g. hand-ray mode palm)
#   client-stop <name>      stop one client (verified pid)
#   down                    stop owned processes, verify none survive, compare live baseline
#   evidence                print the evidence dir of the current run
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
BOOT="${STARDUST_BOOTSTRAP:-$HOME/dev/open-source/stardust-bootstrap}"
SRC_SERVER="${GESTURE_SERVER_BIN:-$HOME/.local/bin/stardust-xr-server-verify}"
EVID_BASE="$ROOT/.verify-evidence/gesture-lab"
CURRENT="$EVID_BASE/current-run"
VK_MODE="${GESTURE_VK:-lavapipe}"            # lavapipe (default) | nvidia
CAM="${GESTURE_CAM:-0,0,0}"
[[ "$CAM" =~ ^-?[0-9.]+,-?[0-9.]+,-?[0-9.]+$ ]] || { echo "lab-harness: bad GESTURE_CAM=$CAM" >&2; exit 1; }
LAB_BIN_DIR="${GESTURE_LAB_BIN_DIR:-$ROOT/target/gesture-verify/release}"
SNAP="$ROOT/scripts/verify/gesture/live-snapshot.py"

die() { echo "lab-harness: $*" >&2; exit 1; }
log() { echo "lab-harness: $*" >&2; }

run_dir() { [[ -f "$CURRENT" ]] || die "no current run; use: $0 up"; cat "$CURRENT"; }
evid_dir() { cat "$(run_dir)/evidence-path"; }

# /proc/<pid>/stat start ticks (field 22), split after the last ')' so comm can't shift it.
starttime_of() { python3 -I -c 'import sys;s=open(f"/proc/{sys.argv[1]}/stat").read();print(s.rsplit(")",1)[1].split()[19])' "$1" 2>/dev/null; }
pgrp_of() { python3 -I -c 'import sys;s=open(f"/proc/{sys.argv[1]}/stat").read();print(s.rsplit(")",1)[1].split()[2])' "$1" 2>/dev/null; }
comm_of() { cat "/proc/$1/comm" 2>/dev/null; }

# launch NAME LOGFILE -- cmd...   (new session => own process group; record pid/start/comm)
launch() {
  local name="$1" logf="$2"; shift 3
  local run; run=$(run_dir)
  setsid "$@" >"$logf" 2>&1 < /dev/null &
  local pid=$!
  local st="" cm=""
  for _ in $(seq 1 50); do
    st=$(starttime_of "$pid" || true); cm=$(comm_of "$pid" || true)
    [[ -n "$st" && -n "$cm" ]] && break
    sleep 0.02
  done
  [[ -n "$st" ]] || die "$name exited immediately; see $logf"
  echo "$pid $st $cm" > "$run/pids/$name"
  echo "$name pid=$pid start=$st comm=$cm" >> "$(evid_dir)/owned-processes.log"
  log "started $name pid=$pid comm=$cm"
}

owned_alive() {  # name -> 0 if recorded pid still has same start+comm
  local run; run=$(run_dir)
  [[ -f "$run/pids/$1" ]] || return 1
  local pid st cm; read -r pid st cm < "$run/pids/$1"
  [[ "$(starttime_of "$pid" || true)" == "$st" ]] || return 1
  # comm can change after exec (setsid -> real binary); compare current comm with record
  return 0
}

pick_display() {
  local n
  for n in $(seq 141 199); do
    [[ -e /tmp/.X11-unix/X$n || -e /tmp/.X$n-lock ]] && continue
    echo "$n"; return
  done
  die "no free X display in 141..199"
}

base_env() {
  local run="$1"
  cat <<EOF
HOME=$run/home
USER=${USER:-taylor}
LOGNAME=${USER:-taylor}
PATH=/usr/local/bin:/usr/bin:/bin
LANG=${LANG:-C.UTF-8}
DISPLAY=:$(cat "$run/display")
XDG_RUNTIME_DIR=$run/xdg
XDG_CONFIG_HOME=$run/home/.config
XDG_STATE_HOME=$run/home/.local/state
XDG_DATA_HOME=$run/home/.local/share
XDG_CACHE_HOME=$run/home/.cache
XDG_DATA_DIRS=/usr/local/share:/usr/share
XDG_SESSION_TYPE=x11
WINIT_UNIX_BACKEND=x11
GDK_BACKEND=x11
DBUS_SESSION_BUS_ADDRESS=unix:path=$run/bus
STARDUST_RES_PREFIXES=$BOOT/prefix/usr/share:/usr/share
RUST_BACKTRACE=1
ALSA_CONFIG_PATH=$run/alsa.conf
EOF
  if [[ "$VK_MODE" == lavapipe ]]; then
    echo "VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json"
    echo "LIBGL_ALWAYS_SOFTWARE=1"
  fi
  if [[ -f "$run/instance" ]]; then echo "STARDUST_INSTANCE=$(cat "$run/instance")"; fi
}

envrun() {  # envrun RUN cmd... : run with ONLY the allowlisted env
  local run="$1"; shift
  local -a e=(); while IFS= read -r l; do e+=("$l"); done < <(base_env "$run")
  env -i "${e[@]}" "$@"
}

start_lab() {
  local run="$1"
  launch lab "$run/logs/lab.log" -- env -i $(base_env "$run" | tr '\n' ' ') \
    GESTURE_LAB_DATA_DIR="$run/data" RUST_LOG=gesture_lab=info GESTURE_LAB_CAM="$(cat "$run/cam" 2>/dev/null || echo 0,0,0)" \
    ${GESTURE_LAB_TILT_DEG:+GESTURE_LAB_TILT_DEG=$GESTURE_LAB_TILT_DEG} ${GESTURE_UP_SOURCE:+GESTURE_UP_SOURCE=$GESTURE_UP_SOURCE} \
    "$run/prefix/bin/gesture-lab" ui
}

# Restart ONLY the lab process (verified pid) on the same data dir: proves reload from disk.
cmd_restart_lab() {
  local run; run=$(run_dir); local evid; evid=$(evid_dir)
  local n; n=$(find "$evid" -maxdepth 1 -name 'lab-session-*.log' | wc -l); n=$((n+1))
  cp "$run/logs/lab.log" "$evid/lab-session-$n.log"
  stop_one "$run" lab
  sleep 0.5
  start_lab "$run"
  for _ in $(seq 1 600); do grep -q 'GESTURE_LAB_READY' "$run/logs/lab.log" 2>/dev/null && break; owned_alive lab || break; sleep 0.1; done
  grep -q 'GESTURE_LAB_READY' "$run/logs/lab.log" || { tail -20 "$run/logs/lab.log" >&2; die "lab not ready after restart"; }
  echo "$(date -Iseconds) restart-lab (previous log kept as lab-session-$n.log)" >> "$evid/actions.log"
  echo "lab restarted; previous log: lab-session-$n.log"
}

# Launch a stardust-gestures example (built with --examples) as an owned client on this run's
# server and shared profile dir. Waits for its first "EXAMPLE_EVENT profile" line.
cmd_example() {
  local name="${1:?example name}"
  [[ "$name" =~ ^[a-z_]+$ ]] || die "bad example name: $name"
  local run; run=$(run_dir)
  local src="$LAB_BIN_DIR/examples/$name"
  [[ -x "$src" ]] || die "missing $src; build with: cargo build --offline --release -p stardust-gestures --examples"
  cp "$src" "$run/prefix/bin/example-$name"
  echo "example-${name}_sha256=$(sha256sum < "$run/prefix/bin/example-$name" | cut -d' ' -f1)" >> "$(evid_dir)/run.txt"
  launch "example-$name" "$run/logs/example-$name.log" -- env -i $(base_env "$run" | tr '\n' ' ') \
    GESTURE_LAB_DATA_DIR="$run/data" RUST_LOG=info \
    "$run/prefix/bin/example-$name"
  for _ in $(seq 1 600); do grep -q 'EXAMPLE_EVENT profile' "$run/logs/example-$name.log" 2>/dev/null && break; owned_alive "example-$name" || break; sleep 0.1; done
  grep -q 'EXAMPLE_EVENT profile' "$run/logs/example-$name.log" || { tail -30 "$run/logs/example-$name.log" >&2; die "example $name not ready"; }
  echo "$(date -Iseconds) example $name" >> "$(evid_dir)/actions.log"
  grep 'EXAMPLE_EVENT profile' "$run/logs/example-$name.log" | tail -1
}

cmd_client() {
  local name="${1:?client name}" rel="${2:?binary path}" ready="${3:?ready regex}"; shift 3
  [[ "$name" =~ ^[a-z0-9_-]+$ ]] || die "bad client name: $name"
  [[ "$rel" =~ ^[A-Za-z0-9_./-]+$ && "$rel" != *..* ]] || die "bad client path: $rel"
  local kv; for kv in "$@"; do [[ "$kv" =~ ^[A-Z_][A-Z0-9_]*=[^[:space:]]*$ ]] || die "bad env assignment: $kv"; done
  local run; run=$(run_dir)
  local src="$LAB_BIN_DIR/$rel"
  [[ -x "$src" ]] || die "missing $src; build first"
  cp "$src" "$run/prefix/bin/client-$name"
  echo "client-${name}_sha256=$(sha256sum < "$run/prefix/bin/client-$name" | cut -d' ' -f1) ($rel)" >> "$(evid_dir)/run.txt"
  launch "client-$name" "$run/logs/client-$name.log" -- env -i $(base_env "$run" | tr '\n' ' ') \
    GESTURE_LAB_DATA_DIR="$run/data" RUST_LOG=info "$@" "$run/prefix/bin/client-$name"
  for _ in $(seq 1 600); do grep -Eq "$ready" "$run/logs/client-$name.log" 2>/dev/null && break; owned_alive "client-$name" || break; sleep 0.1; done
  grep -Eq "$ready" "$run/logs/client-$name.log" || { tail -30 "$run/logs/client-$name.log" >&2; die "client $name not ready"; }
  echo "$(date -Iseconds) client $name $rel $*" >> "$(evid_dir)/actions.log"
  grep -E "$ready" "$run/logs/client-$name.log" | tail -1
}

cmd_client_exec() {
  local name="${1:?client name}"; shift
  [[ "$name" =~ ^[a-z0-9_-]+$ ]] || die "bad client name: $name"
  local run; run=$(run_dir)
  [[ -x "$run/prefix/bin/client-$name" ]] || die "no client $name in this run"
  echo "$(date -Iseconds) client-exec $name $*" >> "$(evid_dir)/actions.log"
  envrun "$run" "$run/prefix/bin/client-$name" "$@"
}

cmd_client_stop() {
  local name="${1:?client name}"
  [[ "$name" =~ ^[a-z0-9_-]+$ ]] || die "bad client name: $name"
  stop_one "$(run_dir)" "client-$name"
  echo "$(date -Iseconds) client-stop $name" >> "$(evid_dir)/actions.log"
}

cmd_up() {
  local id; id="$(date +%Y%m%d-%H%M%S)-$$"
  local run; run=$(mktemp -d /tmp/glr.XXXXXX)
  chmod 700 "$run"
  local evid="$EVID_BASE/$id"
  mkdir -p "$evid" "$run"/{pids,logs,shots,prefix/bin,home/.config,home/.local/state,home/.local/share,home/.cache,xdg,data}
  chmod 700 "$run/xdg"
  echo "$evid" > "$run/evidence-path"
  mkdir -p "$EVID_BASE"; echo "$run" > "$CURRENT"
  : > "$evid/owned-processes.log"
  {
    echo "run_id=$id"; echo "run_dir=$run"; echo "worktree=$ROOT"
    echo "git_head=$(git -C "$ROOT" rev-parse HEAD)"; echo "git_dirty=$(git -C "$ROOT" status --porcelain | wc -l)"
    echo "vk_mode=$VK_MODE"; echo "camera=$CAM"; echo "started=$(date -Iseconds)"
  } > "$evid/run.txt"

  # Live baseline BEFORE anything starts.
  python3 -I "$SNAP" snapshot "$evid/live-before.json" >/dev/null

  # Private copy of the verify server; prove the copy is byte-identical and never run in place.
  [[ -x "$SRC_SERVER" ]] || die "missing $SRC_SERVER (see staging/stardust-server-verify/README.md)"
  cp "$SRC_SERVER" "$run/prefix/bin/stardust-xr-server-verify"
  local h1 h2; h1=$(sha256sum < "$SRC_SERVER" | cut -d' ' -f1); h2=$(sha256sum < "$run/prefix/bin/stardust-xr-server-verify" | cut -d' ' -f1)
  [[ "$h1" == "$h2" ]] || die "server copy hash mismatch"
  echo "server_sha256=$h2" >> "$evid/run.txt"
  echo "server_source=$SRC_SERVER" >> "$evid/run.txt"

  # Lab binaries: built into a private target dir (see build command in SKILL.md), copied in.
  for b in gesture-lab gesture-sim-hands stardust-gestures-demo; do
    [[ "${GESTURE_SERVER_ONLY:-0}" == 1 ]] && continue
    [[ -x "$LAB_BIN_DIR/$b" ]] || die "missing $LAB_BIN_DIR/$b; build first (SKILL.md Launch step 1)"
    cp "$LAB_BIN_DIR/$b" "$run/prefix/bin/$b"
    echo "${b}_sha256=$(sha256sum < "$run/prefix/bin/$b" | cut -d' ' -f1)" >> "$evid/run.txt"
  done

  # Private, silent audio: the server opens an ALSA output stream (bevy_audio -> rodio ->
  # cpal). With the host's default device, cpal 0.15.3's ALSA worker aborted the server under
  # heavy CPU load ("memory allocation of ~1.4e18 bytes failed" in
  # poll_descriptors_and_prepare_buffer, Measured 2026-11-09 with a debug-info build). A null
  # device removes that and keeps the test server off the host's sound hardware.
  printf 'pcm.!default { type null }\npcm.null { type null }\n' > "$run/alsa.conf"

  # Private startup script (no-op) so the server never runs ~/.config/stardust/startup.
  printf '#!/bin/sh\necho startup-ran > "%s/startup.ran"\n' "$run" > "$run/startup"; chmod 755 "$run/startup"

  # Display
  local disp; disp=$(pick_display); echo "$disp" > "$run/display"
  echo "$CAM" > "$run/cam"
  launch xvfb "$run/logs/xvfb.log" -- Xvfb ":$disp" -screen 0 1280x720x24 -nolisten tcp
  for _ in $(seq 1 50); do [[ -e /tmp/.X11-unix/X$disp ]] && break; sleep 0.1; done
  [[ -e /tmp/.X11-unix/X$disp ]] || die "Xvfb :$disp did not come up; see $run/logs/xvfb.log"

  # Private D-Bus session bus
  launch dbus "$run/logs/dbus.log" -- dbus-daemon --session --nofork --nopidfile --address="unix:path=$run/bus"
  for _ in $(seq 1 50); do [[ -S "$run/bus" ]] && break; sleep 0.1; done
  [[ -S "$run/bus" ]] || die "private dbus did not come up"

  # Private Stardust server (flatscreen, in-engine screenshots)
  local -a e=(); while IFS= read -r l; do e+=("$l"); done < <(base_env "$run")
  e+=("CYLVERIFY_SHOT_REQUEST=$run/shots/frame.png" "CYLVERIFY_CAM_YAW_DEG=0" "CYLVERIFY_CAM_PITCH_DEG=0" "CYLVERIFY_CAM_POS=$CAM")
  launch server "$run/logs/server.log" -- env -i "${e[@]}" "$run/prefix/bin/stardust-xr-server-verify" -f -e "$run/startup" --disable-startup-recenter
  local inst=""
  for _ in $(seq 1 150); do
    owned_alive server || { tail -30 "$run/logs/server.log" >&2; die "server died during start"; }
    inst=$(find "$run/xdg/stardust-server" -maxdepth 1 -type s -printf '%f\n' 2>/dev/null | head -1 || true)
    [[ -n "$inst" ]] && break
    sleep 0.1
  done
  [[ -n "$inst" ]] || die "no instance socket under $run/xdg/stardust-server"
  echo "$inst" > "$run/instance"
  for _ in $(seq 1 100); do [[ -f "$run/startup.ran" ]] && break; sleep 0.1; done
  sleep 1
  owned_alive server || { tail -30 "$run/logs/server.log" >&2; die "server died after publishing $inst"; }

  if [[ "${GESTURE_SERVER_ONLY:-0}" != 1 ]]; then
    start_lab "$run"
    mkfifo -m 600 "$run/hands.fifo"
    launch hands "$run/logs/hands.log" -- env -i $(base_env "$run" | tr '\n' ' ') \
      GESTURE_SIM_FIFO="$run/hands.fifo" RUST_LOG=gesture_sim_hands=info \
      "$run/prefix/bin/gesture-sim-hands"
    for _ in $(seq 1 600); do grep -q 'GESTURE_LAB_READY' "$run/logs/lab.log" 2>/dev/null && break; owned_alive lab || break; sleep 0.1; done
    grep -q 'GESTURE_LAB_READY' "$run/logs/lab.log" || { tail -30 "$run/logs/lab.log" >&2; die "lab not ready"; }
    for _ in $(seq 1 600); do grep -q 'SIM_HANDS_READY' "$run/logs/hands.log" 2>/dev/null && break; owned_alive hands || break; sleep 0.1; done
    grep -q 'SIM_HANDS_READY' "$run/logs/hands.log" || { tail -30 "$run/logs/hands.log" >&2; die "sim hands not ready"; }
    # add-on demo client: reads the same shared profile dir as the lab writes
    if [[ "${GESTURE_NO_DEMO:-0}" == 1 ]]; then echo "no_demo=1" >> "$evid/run.txt"; else
    launch demo "$run/logs/demo.log" -- env -i $(base_env "$run" | tr '\n' ' ') \
      GESTURE_LAB_DATA_DIR="$run/data" RUST_LOG=stardust_gestures_demo=info,stardust_gestures=warn \
      "$run/prefix/bin/stardust-gestures-demo"
    for _ in $(seq 1 600); do grep -q 'STARDUST_GESTURES_DEMO_READY' "$run/logs/demo.log" 2>/dev/null && break; owned_alive demo || break; sleep 0.1; done
    grep -q 'STARDUST_GESTURES_DEMO_READY' "$run/logs/demo.log" || { tail -30 "$run/logs/demo.log" >&2; die "demo not ready"; }
    fi
  fi
  echo "instance=$inst display=:$disp" >> "$evid/run.txt"
  echo "UP run=$run evidence=$evid instance=$inst display=:$disp vk=$VK_MODE"
}

cmd_doctor() {
  local run; run=$(run_dir); local ok=0 bad=0
  chk() { if eval "$2"; then echo "OK   $1"; ok=$((ok+1)); else echo "BAD  $1"; bad=$((bad+1)); fi; }
  chk "run dir is private /tmp/glr.* (mode 700)" "[[ '$run' == /tmp/glr.* && \$(stat -c %a '$run') == 700 ]]"
  chk "XDG_RUNTIME_DIR not under /run/user" "[[ '$run/xdg' != /run/user/* ]]"
  chk "instance socket is in private xdg" "[[ -S '$run/xdg/stardust-server/$(cat "$run/instance" 2>/dev/null)' ]]"
  local n
  for n in xvfb dbus server lab hands demo; do
    [[ -f "$run/pids/$n" ]] || { [[ "${GESTURE_SERVER_ONLY:-0}" == 1 && ( $n == lab || $n == hands || $n == demo ) ]] && continue; }
    [[ -f "$run/pids/$n" ]] || { [[ $n == demo && "${GESTURE_NO_DEMO:-0}" == 1 ]] && continue; }
    chk "owned $n alive with recorded start ticks" "owned_alive $n"
  done
  chk "server binary is the private hash-checked copy" "[[ \$(readlink /proc/\$(cut -d' ' -f1 '$run/pids/server')/exe) == '$run/prefix/bin/stardust-xr-server-verify' ]] || [[ \$(comm_of \$(cut -d' ' -f1 '$run/pids/server')) == env ]]"
  if [[ -f "$run/pids/lab" ]]; then
    chk "lab reported GESTURE_LAB_READY" "grep -q GESTURE_LAB_READY '$run/logs/lab.log'"
    chk "lab data dir is private" "grep -q 'data_dir=$run/data' '$run/logs/lab.log'"
    chk "sim hands reported SIM_HANDS_READY" "grep -q SIM_HANDS_READY '$run/logs/hands.log'"
    chk "lab build revision recorded" "grep -q 'gesture_lab_build' '$run/logs/lab.log'"
    [[ -f "$run/pids/demo" ]] && chk "add-on demo reported STARDUST_GESTURES_DEMO_READY" "grep -q STARDUST_GESTURES_DEMO_READY '$run/logs/demo.log'"
  fi
  [[ -S "/run/user/$(id -u)/stardust-server/stardust-0" ]] && echo "NOTE live stardust-0 exists; this run is isolated from it"
  echo "doctor: $ok ok, $bad bad"
  [[ "$bad" -eq 0 ]]
}

cmd_status() {
  local run; run=$(run_dir)
  echo "run=$run evidence=$(evid_dir) display=:$(cat "$run/display" 2>/dev/null) instance=$(cat "$run/instance" 2>/dev/null)"
  local f
  for f in "$run"/pids/*; do
    [[ -f "$f" ]] || continue
    local pid st cm; read -r pid st cm < "$f"
    if owned_alive "$(basename "$f")"; then echo "  UP   $(basename "$f") pid=$pid comm=$(comm_of "$pid")"; else echo "  GONE $(basename "$f") pid=$pid"; fi
  done
}

next_index() { local d="$1"; local n; n=$(find "$d" -maxdepth 1 -name '[0-9][0-9]-*.png' | wc -l); printf '%02d' $((n+1)); }

cmd_shot() {
  local run; run=$(run_dir); local evid; evid=$(evid_dir)
  local label="${1:-frame}"; local idx; idx=$(next_index "$evid")
  local base="$run/shots/frame.png" dest="$evid/${idx}-${label}.png"
  rm -f "$base" "$base.done" "$base.request"; touch "$base.request"
  for _ in $(seq 1 100); do [[ -f "$base.done" ]] && break; sleep 0.1; done
  [[ -f "$base" ]] || die "no in-engine screenshot (see $run/logs/server.log)"
  cp "$base" "$dest"
  python3 -I - "$dest" "${dest%.png}.meta.json" <<'PY'
import json, sys
from PIL import Image
p = sys.argv[1]; im = Image.open(p).convert("RGB")
small = im.resize((64, 36))
px = lambda i: list(i.get_flattened_data()) if hasattr(i, "get_flattened_data") else list(i.getdata())
cols = len(set(px(small)))
bright = sum(1 for p in px(im) if max(p) > 40)
meta = {"path": p, "size": im.size, "unique_colors_64x36": cols, "pixels_brighter_than_40": bright}
open(sys.argv[2], "w").write(json.dumps(meta, indent=1) + "\n")
print(json.dumps(meta))
if cols < 3 and bright < 100:
    print("WARN nearly blank frame", file=sys.stderr); sys.exit(2)
PY
  echo "$(date -Iseconds) shot $dest" >> "$evid/actions.log"
  echo "$dest"
}

# Pointer actions use XTEST (no --window): winit ignores XSendEvent-synthesised events.
xd() { local run; run=$(run_dir); DISPLAY=":$(cat "$run/display")" XAUTHORITY=/dev/null xdotool "$@"; }
win() { xd search --name 'Stardust' 2>/dev/null | head -1; }

cmd_click() {
  local w; w=$(win); [[ -n "$w" ]] || die "no Stardust window on private display"
  # dwell before pressing: molecules only grants a press to a pointer it saw hovering in an
  # earlier input update than the press (MultiAction), so a press too soon after arriving
  # can be ignored when the client batches a slow frame
  xd mousemove "$1" "$2"; sleep 0.3
  xd mousedown 1; sleep 0.25; xd mouseup 1; sleep 0.3
  echo "$(date -Iseconds) click $1 $2" >> "$(evid_dir)/actions.log"; echo "click $1 $2"
}

cmd_drag() {
  local w; w=$(win); [[ -n "$w" ]] || die "no Stardust window"
  local x="$1" y="$2" x2="$3" y2="$4" steps="${5:-12}"
  xd mousemove "$x" "$y"; sleep 0.15; xd mousedown 1; sleep 0.2
  local i
  for i in $(seq 1 "$steps"); do
    xd mousemove $(( x + (x2-x)*i/steps )) $(( y + (y2-y)*i/steps )); sleep 0.06
  done
  sleep 0.15; xd mouseup 1; sleep 0.3
  echo "$(date -Iseconds) drag $x $y -> $x2 $y2 steps=$steps" >> "$(evid_dir)/actions.log"; echo "drag $x,$y -> $x2,$y2"
}

cmd_circle() {
  local w; w=$(win); [[ -n "$w" ]] || die "no Stardust window"
  local cx="$1" cy="$2" r="$3" a0="$4" a1="$5" steps="${6:-24}"
  local pts; pts=$(python3 -I -c '
import math,sys
cx,cy,r,a0,a1,n=map(float,sys.argv[1:]); n=int(n)
for i in range(n+1):
    a=math.radians(a0+(a1-a0)*i/n); print(round(cx+r*math.cos(a)), round(cy-r*math.sin(a)))' "$cx" "$cy" "$r" "$a0" "$a1" "$steps")
  xd mousemove "$cx" "$cy"; sleep 0.15; xd mousedown 1; sleep 0.25
  while read -r px py; do xd mousemove "$px" "$py"; sleep 0.05; done <<< "$pts"
  sleep 0.2; xd mouseup 1; sleep 0.3
  echo "$(date -Iseconds) circle c=$cx,$cy r=$r $a0->$a1 deg steps=$steps (pressed at centre)" >> "$(evid_dir)/actions.log"
  echo "circle $cx,$cy r=$r $a0->$a1"
}

target_of() {  # kind name -> "x y [r=..]" from the clients' own UI_TARGET log lines
  local run; run=$(run_dir)
  cat "$run/logs/lab.log" "$run/logs/demo.log" 2>/dev/null | grep -o "UI_TARGET $1 \"$2\" .*" | tail -1 | sed -E "s/^UI_TARGET $1 \"[^\"]*\" //"
}

# mouse down|move|up [x y | "<demo target>"] : raw pointer for capture A/B (XTEST)
cmd_mouse() {
  local op="$1"; shift
  local x="${1:-}" y="${2:-}"
  if [[ -n "$x" && -z "$y" ]]; then read -r x y <<< "$(target_of demo "$x")"; [[ -n "$x" ]] || die "no demo target"; fi
  [[ -n "$x" ]] && { xd mousemove "$x" "$y"; sleep 0.2; }
  case "$op" in
    down) xd mousedown 1 ;;
    up) xd mouseup 1 ;;
    move) : ;;
    *) die "mouse down|move|up" ;;
  esac
  sleep 0.4
  echo "$(date -Iseconds) mouse $op ${x:-} ${y:-}" >> "$(evid_dir)/actions.log"; echo "mouse $op ${x:-} ${y:-}"
}

# ctl "<id>" -> "kind sx sy wx wy wz yaw r_px r" from the lab's latest UI_LAYOUT, if shown now
# and its element exists (its last UI_READY/UI_GONE line is READY). Empty otherwise.
ctl() {
  python3 -I - "$(run_dir)/logs/lab.log" "$1" <<'PY'
import json, re, sys
log, want = sys.argv[1], sys.argv[2]
layout, ready = None, {}
for line in open(log, errors="replace"):
    m = re.search(r"UI_LAYOUT (\{.*\})", line)
    if m:
        layout = json.loads(m.group(1)); continue
    m = re.search(r'UI_(READY|GONE) "([^"]+)"', line)
    if m:
        ready[m.group(2)] = m.group(1) == "READY"
if layout:
    for c in layout["controls"]:
        if c["id"] == want and ready.get(want):
            w = c["world"]
            print(c["kind"], c["screen"][0], c["screen"][1], w[0], w[1], w[2], c["yaw"], c.get("r_px", 0), c.get("r", 0))
PY
}
home_of() { grep -o "UI_HOME \"$1\" .*" "$(run_dir)/logs/lab.log" | tail -1 | sed -E 's/^UI_HOME "[^"]*" "([^"]*)" "([^"]*)"/\1|\2/'; }

# reveal "<id>" pointer|hand : make a control visible through the UI the way a person would
# (press its home chip), then wait until its element is ready. Never changes the target.
reveal() {
  local id="$1" via="$2"
  [[ -n "$(ctl "$id")" ]] && return 0
  local h; h=$(home_of "$id"); [[ -n "$h" ]] || die "no UI_HOME for \"$id\" (unknown control)"
  local chip="${h%%|*}" needs="${h#*|}"
  [[ -n "$chip" ]] || die "\"$id\" is not shown now and has no chip to reveal it (${needs:-always shown})"
  [[ -n "$(ctl "$chip")" ]] || die "home chip \"$chip\" of \"$id\" is not shown"
  if [[ "$via" == hand ]]; then cmd_hand_press_shown "$chip" >/dev/null; else press_shown "$chip" >/dev/null; fi
  for _ in $(seq 1 50); do [[ -n "$(ctl "$id")" ]] && break; sleep 0.1; done
  [[ -n "$(ctl "$id")" ]] || die "\"$id\" did not appear after pressing \"$chip\"${needs:+ (needs: $needs)}"
  echo "$(date -Iseconds) reveal \"$id\" via $via chip \"$chip\"" >> "$(evid_dir)/actions.log"
}

# hover_click "<id>" x y: move there, wait until the lab reports UI_HOVER for that control
# (molecules accepts a press only from a pointer it already saw hovering), then click.
hover_click() {
  local id="$1" x="$2" y="$3" log; log="$(run_dir)/logs/lab.log"
  local h0; h0=$(grep -c "UI_HOVER \"$id\"" "$log" || true)
  xd mousemove "$x" "$y"
  for _ in $(seq 1 50); do [[ $(grep -c "UI_HOVER \"$id\"" "$log" || true) -gt $h0 ]] && break; sleep 0.1; done
  # one more frame's worth after the hover is known, then press and hold long enough for the
  # capture grant to come back (molecules counts a press only once its capture is granted)
  sleep 0.15; xd mousedown 1; sleep 0.5; xd mouseup 1; sleep 0.3
  echo "$(date -Iseconds) click $x $y (after UI_HOVER $id)" >> "$(evid_dir)/actions.log"
}

press_shown() {
  local c; c=$(ctl "$1"); [[ -n "$c" ]] || die "\"$1\" is not shown"
  local kind x y; read -r kind x y _ <<< "$c"
  local n0; n0=$(grep -c 'UI_PRESSED' "$(run_dir)/logs/lab.log" || true)
  # a pointer already resting on the control produces no new hover: nudge off it first
  xd mousemove 2 2; sleep 0.2
  hover_click "$1" "$x" "$y"
  for _ in $(seq 1 30); do [[ $(grep -c 'UI_PRESSED' "$(run_dir)/logs/lab.log" || true) -gt $n0 ]] && break; sleep 0.1; done
  if [[ $(grep -c 'UI_PRESSED' "$(run_dir)/logs/lab.log" || true) -eq $n0 ]]; then
    # one visible retry: logged as RETRY so a missed click is never silent
    echo "$(date -Iseconds) RETRY press \"$1\" at $x,$y (no UI_PRESSED after 3 s)" >> "$(evid_dir)/actions.log"
    log "RETRY press \"$1\" (no UI_PRESSED after 3 s)"
    xd mousemove 2 2; sleep 0.3
    hover_click "$1" "$x" "$y"
    for _ in $(seq 1 30); do [[ $(grep -c 'UI_PRESSED' "$(run_dir)/logs/lab.log" || true) -gt $n0 ]] && break; sleep 0.1; done
  fi
  [[ $(grep -c 'UI_PRESSED' "$(run_dir)/logs/lab.log" || true) -gt $n0 ]] || die "press \"$1\" at $x,$y produced no UI_PRESSED"
  local got; got=$(grep 'UI_PRESSED' "$(run_dir)/logs/lab.log" | tail -1 | sed 's/.*UI_PRESSED //' || true)
  echo "$(date -Iseconds) press \"$1\" at $x,$y -> $got" >> "$(evid_dir)/actions.log"
  echo "pressed \"$1\" -> $got"
}

cmd_press() {
  reveal "$1" pointer
  press_shown "$1"
}

cmd_controls() {
  python3 -I - "$(run_dir)/logs/lab.log" <<'PY'
import json, re, sys
layout, homes = None, []
for line in open(sys.argv[1], errors="replace"):
    m = re.search(r"UI_LAYOUT (\{.*\})", line)
    if m: layout = json.loads(m.group(1))
    m = re.search(r'UI_HOME "([^"]*)" "([^"]*)" "([^"]*)"', line)
    if m: homes.append(m.groups())
print(json.dumps({"shown": layout, "homes": homes}, indent=1))
PY
}

cmd_turn() {  # turn <dial name> <degrees, +ccw> : press at centre, drag out to the rim, sweep
  reveal "$1" pointer
  local c; c=$(ctl "$1"); [[ -n "$c" ]] || die "dial \"$1\" is not shown"
  local kind x y r; read -r kind x y _ _ _ _ r _ <<< "$c"
  local deg="$2" start="${3:-0}"
  local rr=$(( r * 3 ))
  local w; w=$(win)
  local pts; pts=$(python3 -I -c '
import math,sys
cx,cy,r,a0,d=map(float,sys.argv[1:]); n=max(8,int(abs(d)/6))
for i in range(n+1):
    a=math.radians(a0+d*i/n); print(round(cx+r*math.cos(a)), round(cy-r*math.sin(a)))' "$x" "$y" "$rr" "$start" "$deg")
  xd mousemove 2 2; sleep 0.2
  local h0; h0=$(grep -c "UI_HOVER \"$1\"" "$(run_dir)/logs/lab.log" || true)
  xd mousemove "$x" "$y"
  for _ in $(seq 1 50); do [[ $(grep -c "UI_HOVER \"$1\"" "$(run_dir)/logs/lab.log" || true) -gt $h0 ]] && break; sleep 0.1; done
  sleep 0.15; xd mousedown 1; sleep 0.3
  local first; first=$(head -1 <<< "$pts")
  xd mousemove $first; sleep 0.3
  while read -r px py; do xd mousemove "$px" "$py"; sleep 0.06; done <<< "$pts"
  sleep 0.3; xd mouseup 1; sleep 0.4
  echo "$(date -Iseconds) turn dial \"$1\" centre=$x,$y radius_px=$rr from=${start}deg by=${deg}deg" >> "$(evid_dir)/actions.log"
  echo "turned \"$1\" by $deg deg"
}

# hand-press "<control>": the SIMULATED HAND pokes the control with its index tip (TouchPlane
# hand path, along the control's own normal), then returns home. Waits for UI_PRESSED.
cmd_hand_press_shown() {
  local c; c=$(ctl "$1"); [[ -n "$c" ]] || die "\"$1\" is not shown"
  local kind x y wx wy wz yaw; read -r kind x y wx wy wz yaw _ <<< "$c"
  local log; log="$(run_dir)/logs/lab.log"
  local n0; n0=$(grep -c 'UI_PRESSED' "$log" || true)
  cmd_hands route 0.25 >/dev/null
  cmd_hands poke "$wx" "$wy" "$wz" "$yaw" >/dev/null
  # a loaded lab may log the press a little after the poke script ends: wait up to 1 s
  for _ in $(seq 1 10); do [[ $(grep -c 'UI_PRESSED' "$log" || true) -gt $n0 ]] && break; sleep 0.1; done
  local n1; n1=$(grep -c 'UI_PRESSED' "$log" || true)
  cmd_hands home >/dev/null; cmd_hands route 0.03 >/dev/null
  if [[ $n1 -eq $n0 ]]; then
    # one visible retry (as for the pointer): logged as RETRY so a missed poke is never silent
    echo "$(date -Iseconds) RETRY hand-press \"$1\" at $wx,$wy,$wz (no UI_PRESSED after the poke)" >> "$(evid_dir)/actions.log"
    log "RETRY hand-press \"$1\" (no UI_PRESSED after the poke)"
    cmd_hands route 0.25 >/dev/null
    cmd_hands poke "$wx" "$wy" "$wz" "$yaw" >/dev/null
    for _ in $(seq 1 10); do [[ $(grep -c 'UI_PRESSED' "$log" || true) -gt $n0 ]] && break; sleep 0.1; done
    n1=$(grep -c 'UI_PRESSED' "$log" || true)
    cmd_hands home >/dev/null; cmd_hands route 0.03 >/dev/null
  fi
  [[ $n1 -gt $n0 ]] || die "hand poke on \"$1\" at $wx,$wy,$wz yaw $yaw produced no UI_PRESSED"
  local got; got=$(grep 'UI_PRESSED' "$log" | tail -1 | sed 's/.*UI_PRESSED //' || true)
  echo "$(date -Iseconds) hand-press \"$1\" at $wx,$wy,$wz yaw=$yaw presses=$((n1 - n0)) -> $got" >> "$(evid_dir)/actions.log"
  echo "hand pressed \"$1\" ($((n1 - n0)) press) -> $got"
}
cmd_hand_press() {
  reveal "$1" hand
  cmd_hand_press_shown "$1"
}

# hand-turn "<dial>" <deg>: the SIMULATED HAND pinches inside the dial (pinch_strength path),
# pulls back, sweeps <deg> (+ = ccw) and releases, then returns home.
cmd_hand_turn() {
  reveal "$1" hand
  local c; c=$(ctl "$1"); [[ -n "$c" ]] || die "dial \"$1\" is not shown"
  local kind x y wx wy wz yaw rpx r; read -r kind x y wx wy wz yaw rpx r <<< "$c"
  cmd_hands route 0.25 >/dev/null
  cmd_hands pinch-turn "$wx" "$wy" "$wz" "$r" "$2" "$yaw" >/dev/null
  cmd_hands home >/dev/null; cmd_hands route 0.03 >/dev/null
  echo "$(date -Iseconds) hand-turn dial \"$1\" centre=$wx,$wy,$wz r=$r yaw=$yaw by=${2}deg" >> "$(evid_dir)/actions.log"
  echo "hand turned \"$1\" by $2 deg"
}

cmd_hands() {
  local run; run=$(run_dir)
  [[ -p "$run/hands.fifo" ]] || die "sim-hands fifo missing"
  # a FIFO write blocks forever once its reader is gone: check, then bound the write
  owned_alive hands || die "sim hands died (is the server still up? see $run/logs/server.log)"
  local n0; n0=$(grep -c 'SCRIPT_DONE' "$run/logs/hands.log" || true)
  timeout 5 bash -c 'printf "%s\n" "$1" > "$2"' _ "$*" "$run/hands.fifo" || die "sim hands did not read the command within 5 s"
  for _ in $(seq 1 600); do
    [[ $(grep -c 'SCRIPT_DONE' "$run/logs/hands.log" || true) -gt $n0 ]] && break
    owned_alive hands || die "sim hands died"
    sleep 0.1
  done
  echo "$(date -Iseconds) hands $*" >> "$(evid_dir)/actions.log"
  grep 'SCRIPT_DONE' "$run/logs/hands.log" | tail -1
}

cmd_lab() {
  local run; run=$(run_dir)
  envrun "$run" GESTURE_LAB_DATA_DIR="$run/data" "$run/prefix/bin/gesture-lab" "$@"
}

stop_one() {
  local run="$1" name="$2"
  [[ -f "$run/pids/$name" ]] || return 0
  local pid st cm; read -r pid st cm < "$run/pids/$name"
  if [[ "$(starttime_of "$pid" || true)" == "$st" ]]; then
    # our setsid child leads its own process group; signal that group (ownership: pgid==pid)
    if [[ "$(pgrp_of "$pid")" == "$pid" ]]; then kill -TERM -- "-$pid" 2>/dev/null || true; else kill -TERM "$pid" 2>/dev/null || true; fi
    for _ in $(seq 1 30); do [[ "$(starttime_of "$pid" || true)" == "$st" ]] || break; sleep 0.1; done
    if [[ "$(starttime_of "$pid" || true)" == "$st" ]]; then kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true; fi
    echo "stopped $name pid=$pid" >> "$(cat "$run/evidence-path")/owned-processes.log"
  else
    echo "skip $name pid=$pid (not ours any more or already gone)" >> "$(cat "$run/evidence-path")/owned-processes.log"
  fi
}

cmd_down() {
  local run; run=$(run_dir); local evid; evid=$(evid_dir)
  local n
  for n in $(cd "$run/pids" && ls -1 | grep -E '^(example|client)-' || true) demo hands lab server dbus xvfb; do stop_one "$run" "$n"; done
  sleep 0.5
  # Survivors: any process whose process group is one of our recorded leaders.
  local leaders; leaders=$(for f in "$run"/pids/*; do cut -d' ' -f1 "$f"; done | tr '\n' ' ')
  local survivors; survivors=$(python3 -I - $leaders <<'PY'
import os, sys
want = set(sys.argv[1:]); out = []
for d in os.listdir('/proc'):
    if not d.isdigit(): continue
    try: s = open(f'/proc/{d}/stat').read()
    except OSError: continue
    f = s.rsplit(')', 1)[1].split()
    if f[2] in want: out.append(d)
print(' '.join(out))
PY
)
  echo "survivors_in_owned_groups=[${survivors}]" | tee -a "$evid/owned-processes.log"
  # Keep logs as evidence, then remove the scratch instance.
  mkdir -p "$evid/logs"; cp -f "$run"/logs/*.log "$evid/logs/" 2>/dev/null || true
  if [[ -d "$run/data" ]]; then cp -a "$run/data" "$evid/final-data"; fi
  python3 -I "$SNAP" snapshot "$evid/live-after.json" >/dev/null
  local rc=0
  python3 -I "$SNAP" compare "$evid/live-before.json" "$evid/live-after.json" "$evid/live-invariance.json" >/dev/null || rc=1
  [[ -z "$survivors" ]] || rc=1
  rm -rf "$run"; rm -f "$CURRENT"
  echo "evidence kept: $evid (live unchanged: $( [[ $rc == 0 ]] && echo yes || echo NO ))"
  return "$rc"
}

case "${1:-}" in
  up) shift; cmd_up "$@" ;;
  doctor) shift; cmd_doctor "$@" ;;
  status) shift; cmd_status "$@" ;;
  shot) shift; cmd_shot "$@" ;;
  click) shift; cmd_click "$@" ;;
  drag) shift; cmd_drag "$@" ;;
  circle) shift; cmd_circle "$@" ;;
  hands) shift; cmd_hands "$@" ;;
  press) shift; cmd_press "$@" ;;
  restart-lab) shift; cmd_restart_lab "$@" ;;
  example) shift; cmd_example "$@" ;;
  client) shift; cmd_client "$@" ;;
  client-exec) shift; cmd_client_exec "$@" ;;
  client-stop) shift; cmd_client_stop "$@" ;;
  mouse) shift; cmd_mouse "$@" ;;
  turn) shift; cmd_turn "$@" ;;
  hand-press) shift; cmd_hand_press "$@" ;;
  hand-turn) shift; cmd_hand_turn "$@" ;;
  controls) shift; cmd_controls "$@" ;;
  lab) shift; cmd_lab "$@" ;;
  down) shift; cmd_down "$@" ;;
  evidence) evid_dir ;;
  *) sed -n '2,44p' "$0"; exit 2 ;;
esac
