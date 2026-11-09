#!/usr/bin/env python3
"""Read-only snapshot of protected live processes/services/binaries.

Usage:
  live-snapshot.py snapshot OUT.json
  live-snapshot.py compare BEFORE.json AFTER.json [REPORT.json]   (exit 1 if anything changed)

Reads ONLY: `systemctl --user show -p ActiveState,MainPID,ExecMainStartTimestampMonotonic`,
/proc/<pid>/comm, /proc/<pid>/stat (start ticks), /proc/<pid>/exe (readlink + sha256),
and sha256 / directory listings of installed binaries. It never reads process command
lines, environments, credentials or config files, and never signals any process.
"""
import hashlib, json, os, subprocess, sys, time
from pathlib import Path

HOME = Path.home()
SERVICES = [
    "stardust-session.service", "wayvr-local.service", "wivrn.service",
    "gnome-virtual-monitor.service", "monitor-dashboard.service", "taylor-dashboard.service",
]
# comm values (15-char kernel truncation) of processes that must never change.
PROTECTED_COMM = {
    "gnome-shell", "grok-bot", "wivrn-server", "stardust-xr-ser", "stardust-xr-way",
    "cylinder-layout", "cylinder-shell", "wayvr", "manifold", "comet", "host-mirror",
    "host-mirror-dma", "hexagon", "protostar", "wrist-menu", "spin-sign", "newtons-cradle",
}
INSTALLED = [
    HOME / ".local/bin/cylinder-shell", HOME / ".local/bin/cylinder-layout",
    HOME / ".local/bin/stardust-xr-server-verify", HOME / ".local/bin/host-mirror-dmabuf",
    HOME / "dev/open-source/stardust-bootstrap/prefix/usr/bin/stardust-xr-server",
    HOME / "dev/open-source/stardust-bootstrap/prefix/usr/bin/stardust-xr-wayland-service",
]
LISTED_DIRS = [HOME / ".local/bin", HOME / ".local/libexec", HOME / ".config/stardust"]


def sha256(path):
    h = hashlib.sha256()
    try:
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                h.update(chunk)
        return h.hexdigest()
    except OSError as e:
        return f"unreadable:{e.errno}"


def service(name):
    try:
        out = subprocess.run(
            ["systemctl", "--user", "show", "-p", "ActiveState,MainPID,ExecMainStartTimestampMonotonic", name],
            capture_output=True, text=True, timeout=5,
        ).stdout.strip()
    except Exception as e:  # noqa: BLE001
        out = f"error:{e}"
    return out


def processes():
    procs = {}
    exe_hash_cache = {}
    for d in Path("/proc").iterdir():
        if not d.name.isdigit():
            continue
        try:
            comm = (d / "comm").read_text().strip()
        except OSError:
            continue
        if comm not in PROTECTED_COMM:
            continue
        try:
            stat = (d / "stat").read_text()
            start = stat.rsplit(")", 1)[1].split()[19]
            exe = os.readlink(d / "exe")
        except OSError:
            continue
        if exe not in exe_hash_cache:
            exe_hash_cache[exe] = sha256(d / "exe")
        procs[d.name] = {"comm": comm, "startticks": start, "exe": exe, "sha256": exe_hash_cache[exe]}
    return procs


def listing(d):
    if not d.is_dir():
        return None
    out = {}
    for p in sorted(d.iterdir()):
        try:
            st = p.lstat()
            out[p.name] = [st.st_size, int(st.st_mtime)]
        except OSError:
            pass
    return out


def snapshot():
    return {
        "at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "services": {s: service(s) for s in SERVICES},
        "processes": processes(),
        "installed_sha256": {str(p): sha256(p) for p in INSTALLED if p.exists()},
        "listings": {str(d): listing(d) for d in LISTED_DIRS},
    }


def compare(a, b):
    diffs = []
    for k in ("services", "installed_sha256", "listings"):
        for name in sorted(set(a[k]) | set(b[k])):
            if a[k].get(name) != b[k].get(name):
                diffs.append({"kind": k, "name": name, "before": a[k].get(name), "after": b[k].get(name)})
    for pid, pa in a["processes"].items():
        pb = b["processes"].get(pid)
        if pb != pa:
            diffs.append({"kind": "process", "pid": pid, "before": pa, "after": pb})
    for pid, pb in b["processes"].items():
        if pid not in a["processes"]:
            diffs.append({"kind": "new_protected_comm_process", "pid": pid, "after": pb})
    return diffs


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "snapshot":
        Path(sys.argv[2]).write_text(json.dumps(snapshot(), indent=1) + "\n")
        print(sys.argv[2])
        return 0
    if len(sys.argv) >= 4 and sys.argv[1] == "compare":
        a = json.loads(Path(sys.argv[2]).read_text())
        b = json.loads(Path(sys.argv[3]).read_text())
        diffs = compare(a, b)
        report = {"unchanged": not diffs, "differences": diffs,
                  "checked_services": len(a["services"]), "checked_processes": len(a["processes"]),
                  "checked_installed_binaries": len(a["installed_sha256"])}
        text = json.dumps(report, indent=1)
        if len(sys.argv) >= 5:
            Path(sys.argv[4]).write_text(text + "\n")
        print(text)
        return 0 if not diffs else 1
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
