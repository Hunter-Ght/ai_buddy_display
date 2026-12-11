#!/usr/bin/env python3
"""Offline end-to-end tests of lx04_flash.py against a fake mtkclient. No hardware needed.

    python3 tests/run_tests.py          (inside the kit)   or   python3 flash-kit/tests/run_tests.py
"""
import gzip, hashlib, importlib.util, json, os, random, shutil, struct, subprocess, sys, tempfile, uuid, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
TEMPLATE = HERE.parent if (HERE.parent / "tools").exists() else HERE.parent / "template"   # works inside a built kit too
TOOL = TEMPLATE / "tools" / "lx04_flash.py"
spec = importlib.util.spec_from_file_location("lx04_flash", TOOL)
T = importlib.util.module_from_spec(spec); spec.loader.exec_module(T)
S = 512
DISK = 3000
FLASH = ["lk_a", "boot_a", "tee_a", "odmdtbo_a", "logo", "para", "system_a", "vendor_a"]
PRIV = ["proinfo", "nvram", "persist", "protect1", "protect2", "seccfg", "frp"]
UNT = ["kb", "dkb", "expdb", "flashinfo"]
WIPE = ["metadata", "userdata"]
SLB = ["lk_b", "boot_b", "tee_b", "odmdtbo_b", "system_b", "vendor_b"]
ORDER = ["proinfo", "nvram", "protect1", "protect2", "persist", "seccfg", "lk_a", "lk_b", "boot_a", "boot_b", "para",
         "logo", "odmdtbo_a", "odmdtbo_b", "expdb", "frp", "tee_a", "tee_b", "kb", "dkb", "metadata", "system_a",
         "system_b", "vendor_a", "vendor_b", "userdata", "flashinfo"]


def layout(sizes, tail="flashinfo", moved=None, disk=None):
    """name->(start,sectors); flashinfo pinned at the end so a bigger/smaller userdata only moves the middle."""
    disk = disk or DISK
    out, pos = {}, 34
    for n in ORDER:
        if n == tail:
            continue
        sz = sizes.get(n, 16)
        out[n] = (pos, sz); pos += sz
    fs = sizes.get(tail, 16)
    out[tail] = (disk - 33 - fs, fs)
    assert pos <= out[tail][0], (pos, out[tail])
    for k, v in (moved or {}).items():
        out[k] = v
    return out


def mkgpt(lay, disk=None):
    DISK_ = disk or DISK
    ents = bytearray(128 * 128)
    for i, (n, (s, l)) in enumerate(sorted(lay.items(), key=lambda kv: kv[1][0])):
        e = bytearray(128)
        e[0:16] = uuid.uuid4().bytes; e[16:32] = uuid.uuid4().bytes
        struct.pack_into("<QQ", e, 32, s, s + l - 1)
        e[56:56 + 2 * len(n)] = n.encode("utf-16-le")
        ents[i * 128:(i + 1) * 128] = e
    h = bytearray(92)
    struct.pack_into("<8sIIIIQQQQ", h, 0, b"EFI PART", 0x10000, 92, 0, 0, 1, DISK_ - 1, 34, DISK_ - 34)
    h[56:72] = uuid.uuid4().bytes
    struct.pack_into("<QIII", h, 72, 2, 128, 128, zlib.crc32(bytes(ents)) & 0xFFFFFFFF)
    struct.pack_into("<I", h, 16, zlib.crc32(bytes(h)) & 0xFFFFFFFF)
    primary = bytes(512) + bytes(h) + bytes(512 - 92) + bytes(ents)
    hb = bytearray(h); struct.pack_into("<QQQ", hb, 24, DISK_ - 1, 1, 34)
    struct.pack_into("<Q", hb, 72, DISK_ - 33); struct.pack_into("<I", hb, 16, 0)
    struct.pack_into("<I", hb, 16, zlib.crc32(bytes(hb)) & 0xFFFFFFFF)
    backup = bytes(ents) + bytes(hb) + bytes(512 - 92)
    return primary, backup


def make_disk(path, lay, seed, boot=b"A", disk=None):
    disk = disk or DISK
    rnd = random.Random(seed)
    p, b = mkgpt(lay, disk)
    with open(path, "wb") as f:
        f.truncate(disk * S)
        f.seek(0); f.write(p)
        f.seek((disk - 33) * S); f.write(b)
        for n, (s, l) in lay.items():
            f.seek(s * S); f.write(rnd.randbytes(l * S) if hasattr(rnd, "randbytes") else bytes(rnd.getrandbits(8) for _ in range(l * S)))
    for pt in ("boot1", "boot2"):
        Path(str(path) + "." + pt).write_bytes(boot * 2000)


def make_kit(dest):
    shutil.copytree(TEMPLATE, dest, ignore=shutil.ignore_patterns("images", "reference", "work", "tests", "kit.json", "MANIFEST.sha256", "__pycache__"))
    lay = layout({"system_a": 200, "vendor_a": 100, "userdata": 300})
    p, b = mkgpt(lay)
    (dest / "reference").mkdir(); (dest / "images").mkdir()
    (dest / "reference/gpt_primary.bin").write_bytes(p); (dest / "reference/gpt_backup.bin").write_bytes(b)
    images, rnd = {}, random.Random(99)
    for n in FLASH:
        raw = rnd.randbytes(lay[n][1] * S) if hasattr(rnd, "randbytes") else bytes(lay[n][1] * S)
        with gzip.open(dest / "images" / (n + ".img.gz"), "wb") as g:
            g.write(raw)
        images[n] = {"file": "images/%s.img.gz" % n, "bytes": len(raw), "sha256": hashlib.sha256(raw).hexdigest()}
    pre = {}
    for i in (0, 1):
        fn = "preloader_mmcblk0boot%d.bin" % i
        raw = b"R" * 4000
        with gzip.open(dest / "images" / (fn + ".gz"), "wb") as g:
            g.write(raw)
        pre[fn] = {"file": "images/%s.gz" % fn, "bytes": len(raw), "sha256": hashlib.sha256(raw).hexdigest()}
    cfg = {"kit_version": "test", "device": {"model": "LX04", "disk_sectors": DISK},
           "layout": [{"name": n, "start": s, "sectors": l} for n, (s, l) in lay.items()],
           "classes": {"flash": FLASH, "unit_private": PRIV, "untouched": UNT, "wipe": WIPE, "slot_b": SLB},
           "wipe_bytes": {"userdata": 16 << 20}, "images": images, "preloader": pre,
           "gpt": {"primary": "reference/gpt_primary.bin", "backup": "reference/gpt_backup.bin"},
           "mtk": {"read_flash": ["rf", "{file}"], "read_preloader": ["r", "preloader", "{file}", "--parttype", "{parttype}"],
                   "write_dir": ["wl", "{dir}"], "write_flash": ["wf", "{file}"],
                   "write_preloader": ["w", "preloader", "{file}", "--parttype", "{parttype}"],
                   "multi": ["multi", "{commands}"]},
           "expect_after_boot": {}}
    (dest / "kit.json").write_text(json.dumps(cfg))
    return lay


class Env:
    def __init__(self, root, lay, friend_lay, seed=1):
        self.root = root; self.kit = root / "kit"
        self.ref = make_kit(self.kit)
        self.disk = root / "friend.disk"; make_disk(self.disk, friend_lay, seed)
        self.work = root / "work"; self.bk = root / "backup"
        self.env = dict(os.environ, FAKE_DISK=str(self.disk), LX04_TOOL=str(self.kit / "tools/lx04_flash.py"), LX04_NO_USB_WAIT="1", LX04_NO_ROOT="1")

    def run(self, *args, env=None, expect=0, stdin="\n"):
        cmd = [sys.executable, "-I", str(self.kit / "tools/lx04_flash.py"), "--work", str(self.work),
               "--mtk", "%s %s" % (sys.executable, HERE / "fake_mtk.py")] + list(args)
        r = subprocess.run(cmd, capture_output=True, text=True, env=dict(self.env, **(env or {})), input=stdin)
        if expect is not None and r.returncode != expect:
            print(r.stdout[-2500:], r.stderr[-1500:])
            raise AssertionError("%s -> exit %d (wanted %d)" % (args[0], r.returncode, expect))
        return r

    def sha(self, p=None):
        return hashlib.sha256(Path(p or self.disk).read_bytes()).hexdigest()


def ok(msg):
    print("  ok  ", msg)


def scenario_a(tmp):
    print("A) same layout -> plan A, partitions only")
    e = Env(tmp / "a", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    before = e.sha()
    e.run("backup", "--out", str(e.bk)); ok("backup (two reads agree)")
    r = e.run("plan", "--backup", str(e.bk)); assert "PLAN A" in r.stdout; ok("verdict A")
    r = e.run("flash", "--backup", str(e.bk), "--yes"); ok("flash")
    r = e.run("verify-flash", "--backup", str(e.bk)); assert "ALL PASS" in r.stdout; ok("verify-flash ALL PASS")
    # per-unit untouched, flashed partitions changed
    d0 = Path(str(e.disk)).read_bytes()
    orig = Path(e.bk / "flash.bin").read_bytes()
    for n in PRIV + UNT:
        s, l = e.ref[n]; assert d0[s * S:(s + l) * S] == orig[s * S:(s + l) * S], n
    ok("every per-unit partition byte-identical after flashing")
    e.run("report", "--backup", str(e.bk)); ok("report")
    e.run("restore", "--backup", str(e.bk), "--yes"); assert e.sha() == before; ok("restore returns the exact original disk")
    return e


def scenario_b(tmp):
    print("B) different layout, per-unit partitions in place -> plan B")
    fl = layout({"system_a": 120, "vendor_a": 60, "userdata": 500, "system_b": 200, "vendor_b": 90})
    e = Env(tmp / "b", None, fl)
    before = e.sha()
    e.run("backup", "--out", str(e.bk))
    r = e.run("plan", "--backup", str(e.bk)); assert "PLAN B" in r.stdout; ok("verdict B")
    e.run("flash", "--backup", str(e.bk), "--yes")
    r = e.run("verify-flash", "--backup", str(e.bk)); assert "ALL PASS" in r.stdout, r.stdout; ok("verify-flash ALL PASS (new GPT, slot b cleared)")
    e.run("restore", "--backup", str(e.bk), "--yes"); assert e.sha() == before; ok("restore returns the exact original disk")


def scenario_stop(tmp):
    print("C) per-unit partition at a different place -> STOP")
    e = Env(tmp / "c", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    # build a disk whose GPT puts proinfo and nvram at swapped positions
    lay = layout({"system_a": 200, "vendor_a": 100, "userdata": 300})
    lay["proinfo"], lay["nvram"] = lay["nvram"], lay["proinfo"]
    make_disk(e.disk, lay, 5)
    before = e.sha()
    e.run("backup", "--out", str(e.bk))
    r = e.run("plan", "--backup", str(e.bk), expect=3); assert "STOP" in r.stdout and "proinfo" in r.stdout; ok("plan says STOP, names proinfo")
    r = e.run("flash", "--backup", str(e.bk), "--yes", expect=2); ok("flash refuses")
    assert e.sha() == before; ok("disk untouched")
    print("D) unit with partitions the reference does not know -> STOP until a human allows them")
    e2 = Env(tmp / "d", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    make_disk(e2.disk, {**layout({"system_a": 200, "vendor_a": 100, "userdata": 300}), "cache": (2900, 8)}, 7)
    e2.run("backup", "--out", str(e2.bk))
    r = e2.run("plan", "--backup", str(e2.bk), expect=3); assert "cache" in r.stdout; ok("extra partition 'cache' blocks the plan")
    r = e2.run("plan", "--backup", str(e2.bk), "--allow-extra", "cache"); assert "PLAN B" in r.stdout; ok("--allow-extra cache -> plan B")


def scenario_backup_faults(tmp):
    print("E) flaky reads are caught before anything is written")
    e = Env(tmp / "e", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    r = e.run("backup", "--out", str(e.bk), env={"FAKE_FLIP_READ": "2"}, expect=2)
    assert "differ" in r.stderr; ok("two reads that differ -> backup refused")
    e2 = Env(tmp / "e2", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    r = e2.run("backup", "--out", str(e2.bk), env={"FAKE_SHORT_READ": "1"}, expect=0); ok("short read is retried")
    print("F) kit damage is caught before writing")
    e3 = Env(tmp / "f", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    e3.run("backup", "--out", str(e3.bk)); e3.run("plan", "--backup", str(e3.bk))
    p = e3.kit / "images/system_a.img.gz"
    raw = gzip.decompress(p.read_bytes()); p.write_bytes(gzip.compress(raw[:-1] + b"X"))
    before = e3.sha()
    r = e3.run("flash", "--backup", str(e3.bk), "--yes", expect=2); assert "damaged" in r.stderr; assert e3.sha() == before
    ok("tampered image: flash refused, disk untouched")
    print("G) flash needs a plan for this very backup")
    e4 = Env(tmp / "g", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    e4.run("backup", "--out", str(e4.bk))
    e4.run("flash", "--backup", str(e4.bk), "--yes", expect=2); ok("no plan -> refused")
    e4.run("plan", "--backup", str(e4.bk))
    e4.run("flash", "--backup", str(e4.bk), expect=1, stdin="no\n"); ok("no confirmation -> nothing written")


def scenario_bigger_emmc(tmp):
    print("I) bigger eMMC, stock full A/B layout (like a second real unit) -> plan B on the unit's own table")
    big = DISK + 400
    stock = layout({"system_a": 200, "vendor_a": 100, "system_b": 200, "vendor_b": 100, "userdata": 300}, disk=big)
    e = Env(tmp / "i", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    make_disk(e.disk, stock, 11, disk=big)
    before = e.sha()
    e.run("backup", "--out", str(e.bk)); ok("backup accepts the unit's own (bigger) disk size")
    r = e.run("plan", "--backup", str(e.bk)); assert "PLAN B" in r.stdout and "eMMC size differs" in r.stdout, r.stdout
    ok("verdict B, size difference noted")
    r = e.run("flash", "--backup", str(e.bk), "--yes"); assert "ALL PASS" in r.stdout, r.stdout[-1500:]
    ok("flash + read-back in one go: ALL PASS")
    g = T.read_flash_gpt(e.disk); by = {p["name"]: p for p in g["parts"]}
    orig = {p["name"]: p for p in T.read_flash_gpt(e.bk / "flash.bin")["parts"]}
    assert by["flashinfo"]["start"] == orig["flashinfo"]["start"]; ok("flashinfo stays at the end of the bigger disk")
    assert by["userdata"]["start"] + by["userdata"]["sectors"] == by["flashinfo"]["start"]
    assert by["userdata"]["sectors"] > orig["userdata"]["sectors"]; ok("userdata grows up to flashinfo")
    pg, og = T.read_flash_gpt(e.disk), T.read_flash_gpt(e.bk / "flash.bin")
    assert [p["guid"] for p in pg["parts"]] == [p["guid"] for p in og["parts"]]; ok("the unit keeps its own partition GUIDs")
    d0, o0 = e.disk.read_bytes(), (e.bk / "flash.bin").read_bytes()
    for n in PRIV + UNT:
        st, ln = orig[n]["start"], orig[n]["sectors"]
        assert d0[st * S:(st + ln) * S] == o0[st * S:(st + ln) * S], n
    ok("every per-unit partition byte-identical")
    e.run("restore", "--backup", str(e.bk), "--yes"); assert e.sha() == before; ok("restore returns the exact original disk")
    print("J) eMMC too small for the reference layout -> STOP")
    small = 800
    tiny = layout({"system_a": 60, "vendor_a": 30, "userdata": 100}, disk=small)
    e2 = Env(tmp / "j", None, layout({"system_a": 200, "vendor_a": 100, "userdata": 300}))
    make_disk(e2.disk, tiny, 12, disk=small)
    e2.run("backup", "--out", str(e2.bk))
    r = e2.run("plan", "--backup", str(e2.bk), expect=3); assert "STOP" in r.stdout; ok("plan says STOP")


def scenario_interrupted_write(tmp):
    print("K) a write cut off part-way stops cleanly: no surprise read-back session, the rerun finishes the job")
    fl = layout({"system_a": 120, "vendor_a": 60, "userdata": 500, "system_b": 200, "vendor_b": 90})
    e = Env(tmp / "k", None, fl)
    e.run("backup", "--out", str(e.bk))
    e.run("plan", "--backup", str(e.bk))
    reads = Path(str(e.disk) + ".reads")
    n0 = int(reads.read_text())
    r = e.run("flash", "--backup", str(e.bk), "--yes", env={"FAKE_WRITE_FAIL": "1"}, expect=6)
    assert "do NOT boot" in r.stdout and int(reads.read_text()) == n0, r.stdout[-800:]
    ok("flash stops with exit 6 and does not start a read-back of its own")
    r = e.run("flash", "--backup", str(e.bk), "--yes")
    assert "ALL PASS" in r.stdout, r.stdout[-1500:]; ok("running flash again writes and verifies the unit")


def scenario_negative(tmp):
    print("H) the checks really fail when something is wrong (negative tests)")
    lay = layout({"system_a": 200, "vendor_a": 100, "userdata": 300})
    for what, name, want in (("a flashed partition", "vendor_a", "FAIL vendor_a"), ("a per-unit partition", "nvram", "FAIL nvram")):
        e = Env(tmp / ("h_" + name), None, lay)
        e.run("backup", "--out", str(e.bk)); e.run("plan", "--backup", str(e.bk)); e.run("flash", "--backup", str(e.bk), "--yes")
        s0, l0 = e.ref[name]
        with open(e.disk, "r+b") as f:
            f.seek(s0 * S + 7); f.write(b"\x00\x01\x02")
        r = e.run("verify-flash", "--backup", str(e.bk), expect=4)
        assert want in r.stdout, r.stdout
        ok("corrupting %s is reported (exit 4)" % what)
    e = Env(tmp / "h_wipe", None, lay)
    e.run("backup", "--out", str(e.bk)); e.run("plan", "--backup", str(e.bk)); e.run("flash", "--backup", str(e.bk), "--yes")
    s0, l0 = e.ref["userdata"]
    with open(e.disk, "r+b") as f:
        f.seek(s0 * S); f.write(b"stale user data")
    r = e.run("verify-flash", "--backup", str(e.bk), expect=4); assert "FAIL userdata" in r.stdout
    ok("leftover user data after the wipe is reported")


if __name__ == "__main__":
    tmp = Path(tempfile.mkdtemp(prefix="lx04kit-"))
    try:
        scenario_a(tmp); scenario_b(tmp); scenario_stop(tmp); scenario_backup_faults(tmp); scenario_bigger_emmc(tmp); scenario_interrupted_write(tmp); scenario_negative(tmp)
        print("\nALL SCENARIOS PASSED")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
