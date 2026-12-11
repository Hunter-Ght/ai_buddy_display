#!/usr/bin/env python3
"""Replays the whole flow (backup -> plan -> flash -> verify) against a copy of a REAL unit's dump with the fake
mtkclient, using a built kit. Nothing touches a speaker. Needs ~5x the eMMC size free in WORK (default ~/LX04-rehearsal).

    python3 flash-kit/tests/rehearse_unit.py <unit backup dir> <built kit dir> [expected composed sha256]

The unit backup dir holds flash.bin and preloader_mmcblk0boot0/1.bin (the kit's own backup output). With an expected
sha256 (e.g. of the image that was really flashed onto that unit) it checks the tool composes exactly that image.
"""
import os, shutil, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
unit, kit = Path(sys.argv[1]), Path(sys.argv[2])
expect = sys.argv[3] if len(sys.argv) > 3 else None
work = Path(os.environ.get("WORK", str(Path.home() / "LX04-rehearsal")))
shutil.rmtree(work, ignore_errors=True)
work.mkdir(parents=True)
disk = work / "unit.disk"
print("copying the unit's dump ...")
shutil.copyfile(unit / "flash.bin", disk)
shutil.copyfile(unit / "preloader_mmcblk0boot0.bin", str(disk) + ".boot1")
shutil.copyfile(unit / "preloader_mmcblk0boot1.bin", str(disk) + ".boot2")
env = dict(os.environ, FAKE_DISK=str(disk), LX04_TOOL=str(kit / "tools/lx04_flash.py"), LX04_NO_ROOT="1", LX04_NO_USB_WAIT="1")
tool = [sys.executable, "-I", str(kit / "tools/lx04_flash.py"), "--work", str(work / "work"),
        "--mtk", "%s %s" % (sys.executable, HERE / "fake_mtk.py")]


def run(*args, stdin=""):
    print("\n#", " ".join(args))
    r = subprocess.run(tool + list(args), env=env, text=True, capture_output=True, input=stdin)
    print("\n".join(l for l in r.stdout.splitlines() if not l.startswith("$ "))[-2500:], r.stderr[-800:])
    if r.returncode:
        sys.exit("FAILED: %s (exit %d)" % (args[0], r.returncode))
    return r


bk = work / "backup"
run("backup", "--out", str(bk))
run("plan", "--backup", str(bk))
run("flash", "--backup", str(bk), "--yes")
state = (work / "work/flash_state.json").read_text()
print(state)
if expect:
    ok = expect in state
    print("\ncomposed image equals the one really flashed onto this unit:", "YES" if ok else "NO")
    sys.exit(0 if ok else 1)
