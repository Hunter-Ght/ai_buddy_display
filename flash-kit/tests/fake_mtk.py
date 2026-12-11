#!/usr/bin/env python3
"""A stand-in for mtkclient that works on a disk image file ($FAKE_DISK). Only for the offline tests."""
import os, shutil, sys, importlib.util
from pathlib import Path

disk = Path(os.environ["FAKE_DISK"])
spec = importlib.util.spec_from_file_location("t", os.environ["LX04_TOOL"])
t = importlib.util.module_from_spec(spec); spec.loader.exec_module(t)
counter = Path(str(disk) + ".reads")


def boot_file(pt):
    return Path(str(disk) + "." + pt)


def handle(argv):
    verb = argv[0]
    if verb == "rf":
        n = int(counter.read_text()) + 1 if counter.exists() else 1
        counter.write_text(str(n))
        shutil.copyfile(disk, argv[1])
        if os.environ.get("FAKE_FLIP_READ") == str(n):          # simulate a flaky cable on that read
            with open(argv[1], "r+b") as f:
                f.seek(5000); f.write(b"\xff\xff")
        if os.environ.get("FAKE_SHORT_READ") == str(n):
            os.truncate(argv[1], disk.stat().st_size // 2)
    elif verb == "r" and argv[1] == "preloader":
        shutil.copyfile(boot_file(argv[argv.index("--parttype") + 1]), argv[2])
    elif verb == "wl":
        gpt = t.parse_gpt(disk.read_bytes()[:34 * 512])
        by = {p["name"]: p for p in gpt["parts"]}
        for f in sorted(Path(argv[1]).iterdir()):
            name = f.name.rsplit(".", 1)[0]
            if name not in by:
                print("no such partition", name); sys.exit(1)
            data = f.read_bytes()
            assert len(data) <= by[name]["sectors"] * 512, name
            with open(disk, "r+b") as d:
                d.seek(by[name]["start"] * 512); d.write(data)
            print("wrote", name)
    elif verb == "wf":
        data = Path(argv[1]).read_bytes()
        assert len(data) <= disk.stat().st_size
        if os.environ.get("FAKE_WRITE_FAIL"):                  # cable pulled part-way through the write
            with open(disk, "r+b") as d:
                d.write(data[:1 << 20])
            print("USB error: device disconnected"); sys.exit(1)
        with open(disk, "r+b") as d:
            d.write(data)
    elif verb == "w" and argv[1] == "preloader":
        shutil.copyfile(argv[2], boot_file(argv[argv.index("--parttype") + 1]))
    elif verb == "reset":
        pass
    elif verb in ("-h", "--help"):
        print("rf r wl wf w reset multi")
    else:
        print("unsupported", argv); sys.exit(1)


argv = [a for a in sys.argv[1:] if a != "--noreconnect"]
if argv and argv[0] == "multi":          # several commands in one session, like mtkclient's `multi`
    for c in argv[1].split(";"):
        handle(c.split(" "))
else:
    handle(argv)
