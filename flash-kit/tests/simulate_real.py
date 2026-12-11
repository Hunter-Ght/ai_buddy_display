#!/usr/bin/env python3
"""Author-side check on REAL data: uses the owner's own backup folder as a stand-in 'friend unit' (a sparse 3.6 GB disk
file + fake mtkclient) and runs the full flow with the real kit: backup, plan, flash, verify-flash, restore.

    python3 flash-kit/tests/simulate_real.py <backup_folder> <kit_folder>
"""
import hashlib, os, subprocess, sys, tempfile, shutil, json
from pathlib import Path

bk, kit = Path(sys.argv[1]).expanduser(), Path(sys.argv[2]).expanduser()
tool = kit / "tools" / "lx04_flash.py"
here = Path(__file__).resolve().parent
tmp = Path(tempfile.mkdtemp(prefix="lx04real-", dir=os.environ.get("SIM_TMP")))
disk = tmp / "unit.disk"
cfg = json.load(open(kit / "kit.json"))
S = 512
with open(disk, "wb") as f:
    f.truncate(cfg["device"]["disk_sectors"] * S)
    f.write((bk / "gpt_primary.bin").read_bytes())
    f.seek((cfg["device"]["disk_sectors"] - 33) * S); f.write((bk / "gpt_backup.bin").read_bytes())
    for p in cfg["layout"]:
        img = bk / (p["name"] + ".img")
        if img.exists():
            f.seek(p["start"] * S)
            with open(img, "rb") as s:
                shutil.copyfileobj(s, f, 8 << 20)
shutil.copyfile(bk / "preloader_boot0.bin", str(disk) + ".boot1")
shutil.copyfile(bk / "preloader_boot1.bin", str(disk) + ".boot2")
# make the stand-in differ like a stock unit would: other firmware bytes in the common partitions, other identity
rnd = os.urandom
with open(disk, "r+b") as f:
    for p in cfg["layout"]:
        if p["name"] in ("system_a", "vendor_a", "boot_a", "lk_a"):
            f.seek(p["start"] * S); f.write(rnd(1 << 20))
        if p["name"] in ("proinfo", "nvram", "persist"):
            f.seek(p["start"] * S); f.write(rnd(4096))
env = dict(os.environ, FAKE_DISK=str(disk), LX04_TOOL=str(tool), LX04_NO_USB_WAIT="1", LX04_NO_ROOT="1")
mtk = "%s %s" % (sys.executable, here / "fake_mtk.py")
def run(*a):
    r = subprocess.run([sys.executable, "-I", str(tool), "--work", str(tmp / "work"), "--mtk", mtk, *a], env=env,
                       capture_output=True, text=True, input="\n")
    print("\n$ lx04_flash.py", " ".join(a), "->", r.returncode)
    print("\n".join(r.stdout.strip().splitlines()[-14:]))
    if r.returncode:
        print(r.stderr[-1500:]); sys.exit(1)
    return r.stdout
h = lambda p: hashlib.sha256(Path(p).read_bytes()).hexdigest()
before = h(disk)
run("doctor", "--quick")
run("backup", "--out", str(tmp / "backup"))
out = run("plan", "--backup", str(tmp / "backup")); assert "PLAN A" in out
run("flash", "--backup", str(tmp / "backup"), "--yes")
out = run("verify-flash", "--backup", str(tmp / "backup")); assert "ALL PASS" in out
run("restore", "--backup", str(tmp / "backup"), "--yes")
assert h(disk) == before
print("\nREAL-SIZE SIMULATION PASSED (restore is byte-identical to the original disk)")
shutil.rmtree(tmp, ignore_errors=True)
