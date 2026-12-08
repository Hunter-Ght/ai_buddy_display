#!/usr/bin/env python3
"""Build the LX04 flash kit from a read-only backup made by scripts/lx04_backup.sh.

    scripts/build_flash_kit.py ~/LX04-backup/<id> [out_dir]

Only partitions that are identical on every unit go into the kit. Per-unit partitions
(proinfo, nvram, persist, protect1/2, seccfg, frp ...) and metadata/userdata are never copied.
The result contains Xiaomi/PATECH firmware: it is for private hand-over, never for a public repo.
"""
import sys
sys.dont_write_bytecode = True
import gzip, hashlib, importlib.util, json, re, shutil, tarfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEMPLATE = ROOT / "flash-kit" / "template"
VERSION = "1.1.0"

FLASH = ["lk_a", "boot_a", "tee_a", "odmdtbo_a", "logo", "para", "system_a", "vendor_a"]
UNIT_PRIVATE = ["proinfo", "nvram", "persist", "protect1", "protect2", "seccfg", "frp"]
UNTOUCHED = ["kb", "dkb", "expdb", "flashinfo"]
WIPE = ["metadata", "userdata"]
SLOT_B = ["lk_b", "boot_b", "tee_b", "odmdtbo_b", "system_b", "vendor_b"]
WIPE_BYTES = {"userdata": 16 * 1024 * 1024}

KEEP_PROPS = re.compile(r"^\[(ro\.build\.(?!host)|ro\.product\.|ro\.hardware|ro\.mediatek|ro\.bootimage|ro\.vendor\.build|"
                        r"ro\.crypto|ro\.boot\.(hardware|verifiedbootstate|veritymode|slot_suffix|flash\.locked)|"
                        r"ro\.debuggable|ro\.secure|ro\.adb\.secure|persist\.sys\.usb\.config)")


def sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(8 << 20), b""):
            h.update(b)
    return h.hexdigest()


def gz(src, dst):
    with open(src, "rb") as i, open(dst, "wb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw,
                                                                       compresslevel=9, mtime=0) as o:
        for b in iter(lambda: i.read(8 << 20), b""):
            o.write(b)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    bk = Path(sys.argv[1]).expanduser()
    out = Path(sys.argv[2]).expanduser() if len(sys.argv) > 2 else Path.home() / "LX04-flash-kit"
    kit = out / ("LX04-flash-kit-v" + VERSION)
    if kit.exists():
        shutil.rmtree(kit)
    shutil.copytree(TEMPLATE, kit, ignore=shutil.ignore_patterns("__pycache__"))
    (kit / "tests").mkdir()
    for fn in ("run_tests.py", "fake_mtk.py"):
        shutil.copy(ROOT / "flash-kit" / "tests" / fn, kit / "tests" / fn)
    spec = importlib.util.spec_from_file_location("lx04_flash", kit / "tools" / "lx04_flash.py")
    tool = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(tool)

    # --- reference layout, cross-checked against the live partition list
    g = tool.parse_gpt((bk / "gpt_primary.bin").read_bytes())
    assert g["ok"], g
    live = {}
    for line in (bk / "partitions.tsv").read_text().splitlines():
        t = line.split()
        if len(t) == 4:
            live[t[1]] = (int(t[2]), int(t[3]))
    layout = [{"name": p["name"], "start": p["start"], "sectors": p["sectors"]} for p in g["parts"]]
    for p in layout:
        assert live.get(p["name"]) == (p["start"], p["sectors"]), ("GPT and live table disagree", p, live.get(p["name"]))
    assert {p["name"] for p in layout} == set(live), "partition sets differ"
    names = {p["name"] for p in layout}
    classified = set(FLASH + UNIT_PRIVATE + UNTOUCHED + WIPE + SLOT_B)
    assert names == classified, ("unclassified partitions", names ^ classified)
    disk = g["disk_sectors"]
    by = {p["name"]: p for p in layout}

    # --- images (only the common ones), compressed; checksums are of the raw image
    (kit / "images").mkdir()
    images = {}
    for n in FLASH:
        raw = bk / (n + ".img")
        assert raw.stat().st_size == by[n]["sectors"] * 512, n
        gz(raw, kit / "images" / (n + ".img.gz"))
        images[n] = {"file": "images/%s.img.gz" % n, "bytes": raw.stat().st_size, "sha256": sha(raw)}
        print("  %-10s %8.1f MB -> %8.1f MB" % (n, raw.stat().st_size / 1e6, (kit / images[n]["file"]).stat().st_size / 1e6))
    preloader = {}
    for fn in ("preloader_mmcblk0boot0.bin", "preloader_mmcblk0boot1.bin"):
        src = bk / ("preloader_boot%s.bin" % fn[-5])
        gz(src, kit / "images" / (fn + ".gz"))
        preloader[fn] = {"file": "images/%s.gz" % fn, "bytes": src.stat().st_size, "sha256": sha(src)}

    # --- reference files
    (kit / "reference").mkdir()
    shutil.copy(bk / "gpt_primary.bin", kit / "reference" / "gpt_primary.bin")
    shutil.copy(bk / "gpt_backup.bin", kit / "reference" / "gpt_backup.bin")
    with open(kit / "reference" / "partitions.reference.txt", "w") as f:
        f.write("name        start(sector)  sectors   MiB   class\n")
        for p in sorted(layout, key=lambda x: x["start"]):
            c = ("FLASH" if p["name"] in FLASH else "UNIT-PRIVATE (never written)" if p["name"] in UNIT_PRIVATE
                 else "kept as is" if p["name"] in UNTOUCHED else "wiped" if p["name"] in WIPE else "unused slot b")
            f.write("%-11s %12d %9d %6.1f   %s\n" % (p["name"], p["start"], p["sectors"], p["sectors"] / 2048, c))
    props = [l for l in (bk / "getprop.txt").read_text().splitlines() if KEEP_PROPS.match(l)]
    (kit / "reference" / "getprop.sanitized.txt").write_text("\n".join(props) + "\n")
    (kit / "reference" / "source_unit_hardware.txt").write_text(
        "Unit the firmware was taken from (a working PATECH MOD ROM V3 unit):\n"
        "  SoC        MT8167 (ro.hardware=mt8167)\n  eMMC       Samsung (manfid 0x15), name 4FTE4R, manufactured 10/2021, %d sectors\n"
        "  boot areas 2 x 4 MiB (mmcblk0boot0 / mmcblk0boot1), both hold a preloader\n  RAM        ~1 GB\n"
        "  bootloader locked (ro.boot.flash.locked=1), verifiedbootstate=green with test-keys\n"
        "  Serial numbers, MAC addresses and the eMMC CID are deliberately not recorded here.\n" % disk)
    # a late (2021) unit runs this ROM, so only 'early batch' units are NOT required.

    cfg = {
        "kit_version": VERSION, "built": time.strftime("%Y-%m-%d"),
        "device": {"model": "LX04", "soc": "MT8167", "disk_sectors": disk, "rom": "PATECH MOD ROM V3"},
        "layout": layout,
        "classes": {"flash": FLASH, "unit_private": UNIT_PRIVATE, "untouched": UNTOUCHED, "wipe": WIPE, "slot_b": SLOT_B},
        "wipe_bytes": WIPE_BYTES,
        "images": images, "preloader": preloader,
        "gpt": {"primary": "reference/gpt_primary.bin", "backup": "reference/gpt_backup.bin"},
        "mtk": {
            "read_flash": ["rf", "{file}"],
            "read_preloader": ["r", "preloader", "{file}", "--parttype", "{parttype}"],
            "write_dir": ["wl", "{dir}"],
            "write_flash": ["wf", "{file}"],
            "write_preloader": ["w", "preloader", "{file}", "--parttype", "{parttype}"],
            # several of the above in one download-mode session (commands joined with ';')
            "multi": ["multi", "{commands}"],
        },
        "expect_after_boot": {"ro.build.display.id": "PATECH MOD ROM V3", "ro.product.model": "LX04",
                              "ro.product.device": "mi_lx04", "ro.boot.slot_suffix": "_a", "ro.hardware": "mt8167"},
    }
    (kit / "kit.json").write_text(json.dumps(cfg, indent=2, ensure_ascii=False))

    # --- manifest + tarball
    lines = []
    for p in sorted(kit.rglob("*")):
        if p.is_file() and p.name != "MANIFEST.sha256":
            lines.append("%s  %s" % (sha(p), p.relative_to(kit).as_posix()))
    (kit / "MANIFEST.sha256").write_text("\n".join(lines) + "\n")
    tar = out / (kit.name + ".tar")
    with tarfile.open(tar, "w") as t:
        t.add(kit, arcname=kit.name)
    (out / (kit.name + ".tar.sha256")).write_text("%s  %s\n" % (sha(tar), tar.name))
    print("\nkit    :", kit)
    print("tarball:", tar, "%.0f MB" % (tar.stat().st_size / 1e6))


if __name__ == "__main__":
    main()
