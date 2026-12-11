#!/usr/bin/env python3
"""LX04 flash kit orchestrator. Python 3.8+, standard library only.

It drives mtkclient (https://github.com/bkerler/mtkclient) but keeps every decision on the host:
the unit is first read out completely, its partition table is parsed from that dump and compared
with the reference layout in kit.json, and only then is a write plan produced. Per-unit partitions
(serial, MAC addresses, calibration, lock state) are never written, and the plan is refused if their
position on the unit differs from the reference.

Commands (run them in this order):
  doctor        check python / mtkclient / adb / free space / kit integrity
  backup        read the whole eMMC user area (twice) + both preloaders into a backup folder
                (one download-mode session; on macOS mtkclient runs as root through a password dialog)
  plan          parse the backup, compare layouts, decide plan A / plan B / STOP
  flash         write the plan (needs --yes), then read the unit back and verify it in the same session
  verify-flash  (again) read the unit back and compare it byte for byte with what should be there
  report        write a report that is safe to send back (no serial numbers / MAC)
  verify-boot   after the first boot, check the system over adb and that per-unit data is intact
  restore       write the backup back (undo)
  skip-login    optional, after verify-boot: start without the Xiaomi account sign-in (--undo puts it back)
"""
import argparse, binascii, gzip, hashlib, json, os, platform, shlex, shutil, struct, subprocess, sys, time, zlib
from pathlib import Path

KIT = Path(__file__).resolve().parent.parent
SECTOR = 512
MIB = 1 << 20


# ---------------------------------------------------------------- small helpers
def die(msg, code=2):
    print("\nSTOP: " + msg, file=sys.stderr)
    sys.exit(code)


def load_kit():
    with open(KIT / "kit.json", encoding="utf-8") as f:
        return json.load(f)


def sha256_file(path, start=0, length=None, bufsize=8 * MIB):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        f.seek(start)
        left = length
        while True:
            n = bufsize if left is None else min(bufsize, left)
            if n == 0:
                break
            b = f.read(n)
            if not b:
                if left not in (None, 0):
                    raise IOError("short read in %s" % path)
                break
            h.update(b)
            if left is not None:
                left -= len(b)
    return h.hexdigest()


def slice_sha(path, start_sector, sectors):
    return sha256_file(path, start_sector * SECTOR, sectors * SECTOR)


def human(n):
    return "%.1f MB" % (n / MIB) if n < 1024 * MIB else "%.2f GB" % (n / 1024 / MIB)


def ask(prompt, yes):
    if yes:
        return True
    return input(prompt + " [type YES to continue] ").strip() == "YES"


def read_json(p):
    with open(p, encoding="utf-8") as f:
        return json.load(f)


def write_json(p, obj):
    Path(p).parent.mkdir(parents=True, exist_ok=True)
    with open(p, "w", encoding="utf-8") as f:
        json.dump(obj, f, indent=2, ensure_ascii=False)


# ---------------------------------------------------------------- GPT
def parse_gpt(blob):
    """Parse a GPT given the first 34+ sectors (header at LBA1). Returns dict; never raises on bad CRCs."""
    out = {"ok": False, "problems": [], "parts": []}
    if len(blob) < 3 * SECTOR or blob[512:520] != b"EFI PART":
        out["problems"].append("no 'EFI PART' signature at LBA 1")
        return out
    h = bytearray(blob[512:512 + 92])
    (_, _rev, hsize, hcrc, _r, cur, bak, first, last) = struct.unpack("<8sIIIIQQQQ", bytes(h[:56]))
    entries_lba, n, esz, ecrc = struct.unpack("<QIII", bytes(h[72:92]))
    h[16:20] = b"\0\0\0\0"
    if zlib.crc32(bytes(h[:hsize])) & 0xFFFFFFFF != hcrc:
        out["problems"].append("header CRC mismatch (some MediaTek tools write GPTs without valid CRCs)")
    raw = blob[entries_lba * SECTOR: entries_lba * SECTOR + n * esz]
    if len(raw) < n * esz:
        out["problems"].append("entry table is cut short")
        return out
    if zlib.crc32(raw) & 0xFFFFFFFF != ecrc:
        out["problems"].append("entry table CRC mismatch")
    for i in range(n):
        e = raw[i * esz:(i + 1) * esz]
        if e[:16] == b"\0" * 16:
            continue
        s, l = struct.unpack("<QQ", e[32:48])
        name = e[56:128].decode("utf-16-le", "ignore").split("\0")[0]
        out["parts"].append({"name": name, "start": s, "sectors": l - s + 1, "guid": e[16:32].hex()})
    out.update(ok=True, backup_lba=bak, disk_sectors=bak + 1, first_usable=first, last_usable=last)
    return out


def read_flash_gpt(flash_bin):
    with open(flash_bin, "rb") as f:
        return parse_gpt(f.read(34 * SECTOR))


# ---------------------------------------------------------------- running mtkclient
class Mtk:
    def __init__(self, args, kit):
        cmd = args.mtk or os.environ.get("MTK_CMD") or shutil.which("mtk") or ""
        if not cmd and (Path.home() / "LX04-tools" / "mtk").exists():  # where setup_mtkclient_macos.sh installs it
            cmd = shlex.quote(str(Path.home() / "LX04-tools" / "mtk"))
        if not cmd:
            for guess in (Path.cwd() / "mtkclient" / "mtk.py", Path.home() / "mtkclient" / "mtk.py"):
                if guess.exists():
                    cmd = "%s %s" % (shlex.quote(sys.executable), shlex.quote(str(guess)))
                    break
        self.base = shlex.split(cmd) if cmd else []
        self.extra = shlex.split(args.mtk_extra or "")
        if platform.system() == "Windows" and "--noreconnect" not in self.extra:
            self.extra.append("--noreconnect")
        self.dry = args.dry_run
        self.log = Path(args.work) / "logs"
        self.templates = kit["mtk"]
        # On macOS the BROM exploit needs raw USB access, which libusb only gets as root
        # ("[Errno 13] Access denied"). Run mtkclient through the system password dialog.
        self.as_root = (platform.system() == "Darwin" and os.geteuid() != 0 and not args.no_root
                        and not os.environ.get("LX04_NO_ROOT"))

    def argv(self, key, **fmt):
        return [self.fill(a, fmt) for a in self.templates[key]]

    def session(self, steps, owned=()):
        """Several operations in ONE download-mode session (`mtk multi`), so the human plugs in once.
        steps: [(template key, fmt)]. Falls back to one run per step when a path has a space
        (mtkclient splits multi commands on spaces). Returns the exit code."""
        parts = [self.argv(k, **f) for k, f in steps]
        if len(parts) == 1 or any(" " in a for p in parts for a in p) or "multi" not in self.templates:
            rc = 0
            for (k, f) in steps:
                rc = rc or self.run(k, _owned=owned, **f)
            return rc
        return self.run("multi", _owned=owned, commands=";".join(" ".join(p) for p in parts))

    def available(self):
        return bool(self.base)

    def run(self, key, _owned=(), **fmt):
        if not self.base:
            die("mtkclient not found. Install it (docs/01-install.md) or pass --mtk '<command>' / set MTK_CMD.")
        full = self.base + self.argv(key, **fmt) + self.extra
        print("\n$ " + ("(as root) " if self.as_root else "") + " ".join(shlex.quote(a) for a in full))
        if self.dry:
            print("  (dry run: not executed)")
            return 0
        self.log.mkdir(parents=True, exist_ok=True)
        logf = self.log / ("%s-%s.log" % (time.strftime("%Y%m%d-%H%M%S"), key))
        if self.as_root:
            rc = self._run_as_root(full, logf, _owned)
        else:
            # cwd = the work folder: mtkclient writes hwparam.json (chip IDs) and .state where it runs
            with open(logf, "w", encoding="utf-8") as lf:
                p = subprocess.Popen(full, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace",
                                     cwd=str(self.log.parent))
                for line in p.stdout:
                    sys.stdout.write(line)
                    lf.write(line)
                rc = p.wait()
        print("  exit code %d (log: %s)" % (rc, logf))
        return rc

    def _run_as_root(self, full, logf, owned):
        """macOS: run through `osascript ... with administrator privileges` (a password dialog),
        stream the log, then give every file written back to the user."""
        mine = "%d:%d" % (os.getuid(), os.getgid())
        targets = " ".join(shlex.quote(str(t)) for t in [self.log] + [Path(o) for o in owned])
        script = "cd %s && %s > %s 2>&1; rc=$?; chown -R %s %s; exit $rc" % (
            shlex.quote(str(self.log.parent)), " ".join(shlex.quote(a) for a in full), shlex.quote(str(logf)), mine,
            targets + " " + shlex.quote(str(self.log.parent)))
        esc = script.replace("\\", "\\\\").replace('"', '\\"')
        print("  macOS asks for your login password now (mtkclient needs root for USB access).")
        p = subprocess.Popen(["osascript", "-e", 'do shell script "%s" with administrator privileges with prompt '
                              '"LX04 flash kit: mtkclient needs administrator access to the speaker over USB"' % esc])
        pos = 0
        while True:
            done = p.poll() is not None
            if logf.exists():
                with open(logf, "r", encoding="utf-8", errors="replace") as lf:
                    lf.seek(pos)
                    chunk = lf.read()
                    pos = lf.tell()
                if chunk:
                    sys.stdout.write(chunk)
                    sys.stdout.flush()
            if done:
                return p.returncode
            time.sleep(1)

    @staticmethod
    def fill(a, fmt):
        for k, v in fmt.items():
            a = a.replace("{%s}" % k, str(v))
        return a


def mtk_usb_present():
    """Is any MediaTek USB device (vendor 0x0e8d: the speaker booted, in BROM, or a stale session) attached?
    None when this cannot be told (Windows, or the lookup failed)."""
    try:
        if platform.system() == "Darwin":
            out = subprocess.run(["ioreg", "-r", "-c", "IOUSBHostDevice", "-l", "-w0"], capture_output=True,
                                 text=True, timeout=15).stdout
            if '"idVendor"' not in out:  # older macOS: the legacy USB plane
                out = subprocess.run(["ioreg", "-p", "IOUSB", "-l", "-w0"], capture_output=True, text=True,
                                     timeout=15).stdout
            return '"idVendor" = 3725' in out
        if platform.system() == "Linux":
            for v in Path("/sys/bus/usb/devices").glob("*/idVendor"):
                if v.read_text().strip().lower() == "0e8d":
                    return True
            return False
    except Exception:
        return None
    return None


def need_unit(what, dry=False):
    """Before every download-mode session: the unit must be UNPLUGGED when mtkclient starts. A unit left
    attached (still in download mode after the previous session, or half-way through a failed one) is grabbed
    at once or fails the handshake, and mtkclient then gives up within seconds, before the human replugs."""
    print("\n>>> %s" % what)
    if not dry and not os.environ.get("LX04_NO_USB_WAIT") and mtk_usb_present():
        print(">>> The speaker is still connected to this computer.")
        print(">>> UNPLUG its USB cable and its power now (waiting up to 15 minutes) ...", flush=True)
        until = time.time() + 900
        while mtk_usb_present():
            if time.time() > until:
                die("the speaker was not unplugged; nothing was started. Unplug it and run the same command again.")
            time.sleep(2)
        print(">>> Unplugged. Good.")
        time.sleep(3)
    print(">>> NOW: %stype the password, then hold VOLUME UP and plug the USB cable in; keep holding until"
          % ("a macOS password dialog appears first - " if platform.system() == "Darwin" else ""))
    print(">>> mtkclient says the device was found, then let go (docs/02-download-mode.md).")
    print(">>> From then on do not touch the cable until this command has finished.", flush=True)


def wait_replug(msg):
    """Ask the human to replug; without a terminal (an agent running us) stop cleanly instead."""
    try:
        input(msg)
    except EOFError:
        die("needs the unit replugged in download mode; run the same command again (complete files are kept)")


# ---------------------------------------------------------------- commands
def cmd_doctor(a, kit):
    ok = True
    print("python        :", sys.version.split()[0], "OK" if sys.version_info >= (3, 8) else "TOO OLD (need 3.8+)")
    m = Mtk(a, kit)
    print("mtkclient     :", " ".join(m.base) if m.base else "NOT FOUND")
    if m.base:
        try:
            r = subprocess.run(m.base + ["-h"], capture_output=True, text=True, timeout=120)
            text = (r.stdout or "") + (r.stderr or "")
            for verb in sorted({t[0] for t in kit["mtk"].values()}):
                if verb == "multi" and verb not in text:
                    print("  verb %-8s: not available (each step will need its own replug)" % verb)
                    continue
                print("  verb %-8s: %s" % (verb, "ok" if verb in text else "NOT MENTIONED in `mtk -h` (check docs/07-troubleshooting.md)"))
        except Exception as e:
            print("  could not run mtkclient:", e)
            ok = False
    else:
        ok = False
    if m.as_root:
        print("macOS         : mtkclient will run as root through a password dialog (needed for USB access)")
    print("adb           :", find_adb() or "not found (only needed for verify-boot)")
    work = Path(a.work)
    work.mkdir(parents=True, exist_ok=True)
    free = shutil.disk_usage(work).free
    need = int(kit["device"]["disk_sectors"] * SECTOR * 3.2) + 2500 * MIB
    print("free space    : %s here (need about %s for 2 reads + composed image + staged files) %s" %
          (human(free), human(need), "OK" if free >= need else "NOT ENOUGH"))
    ok &= free >= need
    print("kit integrity :", end=" ")
    bad = check_manifest(quick=a.quick)
    print("OK" if not bad else "BROKEN: " + ", ".join(bad[:5]))
    ok &= not bad
    print("\n" + ("doctor: ready" if ok else "doctor: fix the items above first"))
    return 0 if ok else 1


def check_manifest(quick=False):
    bad = []
    mf = KIT / "MANIFEST.sha256"
    if not mf.exists():
        return ["MANIFEST.sha256 missing"]
    for line in mf.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        digest, rel = line.split("  ", 1)
        p = KIT / rel
        if not p.exists():
            bad.append(rel + " (missing)")
        elif quick and p.stat().st_size > 50 * MIB:
            continue
        elif sha256_file(p) != digest:
            bad.append(rel)
    return bad


def disk_bytes_of(flash_bin):
    """The unit's disk size as its own GPT says (backup header at the last LBA), or None."""
    try:
        g = read_flash_gpt(flash_bin)
    except OSError:
        return None
    return g["disk_sectors"] * SECTOR if g.get("ok") else None


def read_complete(p):
    """A full read: as long as the disk its own GPT describes."""
    if not p.exists() or p.stat().st_size < 34 * SECTOR:
        return False
    want = disk_bytes_of(p)
    return want is not None and p.stat().st_size == want


def cmd_backup(a, kit):
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    m = Mtk(a, kit)
    reads = ["flash.bin"] + ([] if a.once else ["flash_second_read.bin"])
    pre = [("boot1", "preloader_mmcblk0boot0.bin"), ("boot2", "preloader_mmcblk0boot1.bin")]
    for attempt in (1, 2, 3):
        steps = [("read_flash", {"file": out / n}) for n in reads if a.dry_run or not read_complete(out / n)]
        steps += [("read_preloader", {"file": out / fn, "parttype": pt}) for pt, fn in pre
                  if a.dry_run or not ((out / fn).exists() and (out / fn).stat().st_size > 0)]
        if not steps:
            break
        for _, f in steps:
            if Path(f["file"]).exists():
                Path(f["file"]).unlink()
        need_unit("STEP 1: read the whole eMMC twice and both boot areas (one session, about 40 minutes). "
                  "Nothing is written to the unit.", a.dry_run)
        m.session(steps, owned=[out])
        if a.dry_run:
            return 0
        missing = [n for n in reads if not read_complete(out / n)]
        if not missing:
            continue
        print("read incomplete: %s (attempt %d/3). Complete files are kept." % (", ".join(missing), attempt))
        if attempt == 3:
            die("could not read the whole flash; see docs/07-troubleshooting.md")
        wait_replug("Replug with VOLUME UP held, then press Enter... ")
    return cmd_check_backup(a, kit, out)


def cmd_check_backup(a, kit, out=None):
    out = Path(out or a.backup)
    fb = out / "flash.bin"
    if not fb.exists():
        die("%s not found" % fb)
    if not read_complete(fb):
        die("flash.bin is not a complete read of the unit (its size does not match the disk its own partition "
            "table describes). Run backup again.")
    g = read_flash_gpt(fb)
    ref_bytes = kit["device"]["disk_sectors"] * SECTOR
    if fb.stat().st_size != ref_bytes:
        print("note: this unit's eMMC is %s, the reference's %s (fine; `plan` adapts the layout)." %
              (human(fb.stat().st_size), human(ref_bytes)))
    if not g["ok"]:
        die("the unit's partition table could not be read: " + "; ".join(g["problems"]))
    names = [p["name"] for p in g["parts"]]
    print("\nunit partition table: %d partitions, %s" % (len(names), ", ".join(names)))
    for pr in g["problems"]:
        print("  note:", pr)
    h1 = sha256_file(fb)
    info = {"flash_sha256": h1, "gpt": g, "created": time.strftime("%Y-%m-%d %H:%M:%S")}
    sec = out / "flash_second_read.bin"
    if sec.exists():
        h2 = sha256_file(sec)
        info["second_read_sha256"] = h2
        if h1 != h2:
            die("the two reads of the unit differ (USB or cable trouble). Use another cable/port and read again. "
                "Nothing has been written.")
        print("two independent reads are identical: %s" % h1[:16])
    else:
        print("WARNING: only one read was made (--once). A second read is strongly recommended.")
    for fn in ("preloader_mmcblk0boot0.bin", "preloader_mmcblk0boot1.bin"):
        p = out / fn
        info[fn] = sha256_file(p) if p.exists() and p.stat().st_size else None
        print("%-30s %s" % (fn, info[fn][:16] if info[fn] else "MISSING (flash with --with-preloader will refuse)"))
    # per-unit partitions: print a fingerprint so the human can compare after flashing
    by = {p["name"]: p for p in g["parts"]}
    info["private_fingerprint"] = {n: slice_sha(fb, by[n]["start"], by[n]["sectors"])
                                   for n in kit["classes"]["unit_private"] if n in by}
    write_json(out / "backup_manifest.json", info)
    print("\nbackup OK -> %s" % out)
    print("KEEP THIS FOLDER. It is the only way back to the unit's original firmware and identity.")
    return 0


def load_backup(out, kit):
    out = Path(out)
    mf = out / "backup_manifest.json"
    if not mf.exists():
        die("no verified backup in %s. Run `backup` first." % out)
    info = read_json(mf)
    fb = out / "flash.bin"
    if not fb.exists() or sha256_file(fb) != info["flash_sha256"]:
        die("flash.bin does not match the backup manifest (file changed or damaged)")
    return info, fb


def target_layout(kit, gpt):
    """Where everything goes on THIS unit: partitions the kit writes, wipes or clears take the reference
    positions; per-unit and kept partitions (and extras) stay exactly where the unit has them; userdata
    runs from its reference start up to the next kept partition (on a bigger eMMC it simply grows).
    Returns ({name: [start, sectors]}, problems)."""
    ref = {p["name"]: p for p in kit["layout"]}
    cls = kit["classes"]
    fr = {p["name"]: p for p in gpt["parts"]}
    kept = set(cls["unit_private"]) | set(cls["untouched"])
    lay, problems = {}, []
    for n, p in fr.items():
        if n in kept or n not in ref:
            lay[n] = [p["start"], p["sectors"]]
    for n, r in ref.items():
        if n in kept:
            continue
        if n not in fr:
            problems.append("partition '%s' is missing on this unit" % n)
            continue
        lay[n] = [r["start"], r["sectors"]]
    if "userdata" in lay and "userdata" not in kept:
        u0 = lay["userdata"][0]
        nxt = min([v[0] for k, v in lay.items() if k != "userdata" and v[0] > u0] + [gpt["last_usable"] + 1])
        lay["userdata"][1] = nxt - u0
        if lay["userdata"][1] < ref["userdata"]["sectors"] // 2:
            problems.append("userdata would shrink to %s" % human(lay["userdata"][1] * SECTOR))
    spans = sorted((v[0], v[0] + v[1] - 1, k) for k, v in lay.items())
    for (s0, e0, n0), (s1, e1, n1) in zip(spans, spans[1:]):
        if s1 <= e0:
            problems.append("'%s' would overlap '%s' (the unit's disk is too small or laid out differently)" % (n0, n1))
    for s0, e0, n0 in spans:
        if s0 < gpt["first_usable"] or e0 > gpt["last_usable"]:
            problems.append("'%s' would fall outside the unit's usable disk area" % n0)
    return lay, problems


def make_plan(kit, gpt, allow_extra=(), allow_untouched_move=False):
    ref = {p["name"]: p for p in kit["layout"]}
    cls = kit["classes"]
    fr = {p["name"]: p for p in gpt["parts"]}
    reasons, notes = [], []
    if gpt["disk_sectors"] != kit["device"]["disk_sectors"]:
        notes.append("eMMC size differs from the reference (%s vs %s): the unit's own partition table is adapted, "
                     "userdata takes the difference" % (human(gpt["disk_sectors"] * SECTOR),
                                                       human(kit["device"]["disk_sectors"] * SECTOR)))
    same = lambda n: n in fr and fr[n]["start"] == ref[n]["start"] and fr[n]["sectors"] == ref[n]["sectors"]
    for n in cls["unit_private"]:
        if n not in ref:
            continue
        if n not in fr:
            reasons.append("per-unit partition '%s' is missing on this unit" % n)
        elif not same(n):
            reasons.append("per-unit partition '%s' sits somewhere else (unit %d+%d, reference %d+%d)" % (
                n, fr[n]["start"], fr[n]["sectors"], ref[n]["start"], ref[n]["sectors"]))
    for n in cls["untouched"]:
        if n in ref and not same(n):
            notes.append("partition '%s' (kept as is) sits elsewhere on this unit; it stays where it is" % n)
    extra = [n for n in fr if n not in ref and n not in allow_extra]
    if extra:
        reasons.append("this unit has partitions the reference does not: %s (pass --allow-extra NAME once a human "
                       "has checked they hold nothing per-unit)" % ", ".join(extra))
    lay, problems = target_layout(kit, gpt)
    reasons += problems
    layout_equal = all(same(n) for n in ref) and not [n for n in fr if n not in ref]
    if reasons:
        return {"verdict": "STOP", "reasons": reasons, "notes": notes}
    if layout_equal:
        return {"verdict": "A", "reasons": [], "notes": ["layout identical to the reference: only partitions are written, "
                                                         "the partition table is left alone"],
                "layout": {n: [p["start"], p["sectors"]] for n, p in fr.items()}}
    moved = [n for n in lay if n in fr and (fr[n]["start"], fr[n]["sectors"]) != tuple(lay[n])]
    notes.append("the unit's own partition table is rewritten for: " + ", ".join(moved) +
                 "; every per-unit and kept partition stays where it is")
    notes.append("userdata becomes %s (was %s)" % (human(lay["userdata"][1] * SECTOR), human(fr["userdata"]["sectors"] * SECTOR)))
    return {"verdict": "B", "reasons": [], "notes": notes, "layout": lay}


def build_gpt(fb, lay):
    """The unit's own GPT (its GUIDs, names, attributes) with entries moved to `lay`.
    Returns (primary bytes for LBA 0.., backup bytes for the last LBAs, backup start LBA)."""
    with open(fb, "rb") as f:
        head = bytearray(f.read(34 * SECTOR))
        hdr = bytearray(head[SECTOR:2 * SECTOR])
        hsize, = struct.unpack_from("<I", hdr, 12)
        my, alt = struct.unpack_from("<QQ", hdr, 24)
        ent_lba, n, esz = struct.unpack_from("<QII", hdr, 72)
        nsec = (n * esz + SECTOR - 1) // SECTOR
        f.seek(ent_lba * SECTOR)
        ents = bytearray(f.read(nsec * SECTOR))
    for i in range(n):
        e = ents[i * esz:(i + 1) * esz]
        if e[:16] == b"\0" * 16:
            continue
        name = bytes(e[56:128]).decode("utf-16-le", "ignore").split("\0")[0]
        if name in lay:
            s0, l0 = lay[name]
            struct.pack_into("<QQ", ents, i * esz + 32, s0, s0 + l0 - 1)
    ecrc = zlib.crc32(bytes(ents[:n * esz])) & 0xFFFFFFFF
    def header(cur, other, entries_at):
        h = bytearray(hdr)
        struct.pack_into("<QQ", h, 24, cur, other)
        struct.pack_into("<Q", h, 72, entries_at)
        struct.pack_into("<I", h, 88, ecrc)
        struct.pack_into("<I", h, 16, 0)
        struct.pack_into("<I", h, 16, zlib.crc32(bytes(h[:hsize])) & 0xFFFFFFFF)
        return h
    primary = bytes(head[:SECTOR]) + bytes(header(1, alt, ent_lba)) + bytes(ents)
    backup = bytes(ents) + bytes(header(alt, 1, alt - nsec))
    return primary, backup, alt - nsec


def cmd_plan(a, kit):
    info, fb = load_backup(a.backup, kit)
    g = read_flash_gpt(fb)
    plan = make_plan(kit, g, a.allow_extra.split(",") if a.allow_extra else (), a.allow_untouched_move)
    pl_same = []
    for i, fn in enumerate(("preloader_mmcblk0boot0.bin", "preloader_mmcblk0boot1.bin")):
        ref_h = kit["preloader"][fn]["sha256"]
        pl_same.append(info.get(fn) == ref_h)
    plan["preloader_identical_to_reference"] = pl_same
    plan["backup_flash_sha256"] = info["flash_sha256"]
    plan["created"] = time.strftime("%Y-%m-%d %H:%M:%S")
    write_json(Path(a.work) / "plan.json", plan)
    print("\nVERDICT:", {"A": "PLAN A (write partitions only)", "B": "PLAN B (replace partition table + partitions)",
                         "STOP": "STOP (do not flash)"}[plan["verdict"]])
    for r in plan["reasons"]:
        print("  reason:", r)
    for n in plan["notes"]:
        print("  note  :", n)
    print("  unit preloaders identical to the reference's: boot0=%s boot1=%s" % tuple(pl_same))
    if plan["verdict"] == "STOP":
        print("\nDo not flash. Report the reasons above to the human (docs/03-partition-policy.md).")
        return 3
    print("\nNext: show this to the human, get an explicit OK, then run `flash --backup %s --yes`." % a.backup)
    return 0


def stage_images(kit, stage, gpt_by_name):
    """Decompress the kit images into stage/<name>.bin (sha-checked). Returns {name: path}."""
    stage.mkdir(parents=True, exist_ok=True)
    priv = set(kit["classes"]["unit_private"]) | set(kit["classes"]["untouched"])
    paths = {}
    for name in kit["classes"]["flash"]:
        meta = kit["images"][name]
        if name in priv:
            die("internal error: %s is classified per-unit" % name)
        dst = stage / (name + ".bin")
        if dst.exists() and dst.stat().st_size == meta["bytes"] and sha256_file(dst) == meta["sha256"]:
            paths[name] = dst
            continue
        print("unpacking %s (%s)" % (name, human(meta["bytes"])))
        h = hashlib.sha256()
        with gzip.open(KIT / meta["file"], "rb") as src, open(dst, "wb") as out:
            while True:
                b = src.read(8 * MIB)
                if not b:
                    break
                h.update(b)
                out.write(b)
        if h.hexdigest() != meta["sha256"] or dst.stat().st_size != meta["bytes"]:
            die("%s is damaged (checksum after unpacking differs). Re-download the kit." % name)
        paths[name] = dst
    return paths


def wipe_files(kit, stage):
    ref = {p["name"]: p for p in kit["layout"]}
    out = {}
    for name in kit["classes"]["wipe"]:
        size = min(ref[name]["sectors"] * SECTOR, kit["wipe_bytes"].get(name, ref[name]["sectors"] * SECTOR))
        p = stage / (name + ".bin")
        with open(p, "wb") as f:
            f.write(b"\0" * size)
        out[name] = p
    return out


def zero_files(kit, stage, names):
    ref = {p["name"]: p for p in kit["layout"]}
    out = {}
    for name in names:
        p = stage / (name + ".zero")
        with open(p, "wb") as f:
            f.write(b"\0" * (ref[name]["sectors"] * SECTOR))
        out[name] = p
    return out


def compose(kit, fb, dest, images, wipes, lay):
    """The unit's own dump + its adapted partition table + the kit images at their new places.
    Proves every per-unit / kept region is still byte-identical to the dump."""
    print("composing the new flash image (%s) ..." % human(Path(fb).stat().st_size))
    shutil.copyfile(fb, dest)
    primary, backup, backup_lba = build_gpt(fb, lay)
    with open(dest, "r+b") as f:
        f.seek(0)
        f.write(primary)
        f.seek(backup_lba * SECTOR)
        f.write(backup)
        for name, p in list(images.items()) + list(wipes.items()):
            f.seek(lay[name][0] * SECTOR)
            with open(p, "rb") as src:
                shutil.copyfileobj(src, f, 8 * MIB)
    g = read_flash_gpt(dest)
    if not g["ok"] or g["problems"]:
        die("internal check failed: the composed partition table does not parse cleanly. Nothing was written.")
    if {p["name"]: [p["start"], p["sectors"]] for p in g["parts"]} != {k: list(v) for k, v in lay.items()}:
        die("internal check failed: the composed partition table is not the planned one. Nothing was written.")
    for n in kit["classes"]["unit_private"] + kit["classes"]["untouched"]:
        if n in lay:
            s0, l0 = lay[n]
            if slice_sha(fb, s0, l0) != slice_sha(dest, s0, l0):
                die("internal check failed: composed image changes %s. Nothing was written." % n)
    print("composed image keeps every per-unit partition identical to the unit's own dump: OK")
    return sha256_file(dest)


def cmd_flash(a, kit):
    info, fb = load_backup(a.backup, kit)
    pf = Path(a.work) / "plan.json"
    if not pf.exists():
        die("run `plan` first")
    plan = read_json(pf)
    if plan["backup_flash_sha256"] != info["flash_sha256"]:
        die("the plan was made for a different backup. Run `plan` again.")
    if plan["verdict"] == "STOP":
        die("the plan verdict is STOP. Do not flash this unit.")
    if a.with_preloader:
        for fn in ("preloader_mmcblk0boot0.bin", "preloader_mmcblk0boot1.bin"):
            if not info.get(fn):
                die("no backup of %s: refusing to overwrite the preloader without one" % fn)
    print("\nAbout to flash with PLAN %s%s." % (plan["verdict"], " + preloader" if a.with_preloader else ""))
    print("The unit's own full backup is in %s (restore with `restore`)." % a.backup)
    if not a.dry_run and not ask("Write to the unit now?", a.yes):
        die("not confirmed", 1)
    g = read_flash_gpt(fb)
    lay = {k: list(v) for k, v in plan["layout"].items()}
    stage = Path(a.work) / "stage"
    images = stage_images(kit, stage, {p["name"]: p for p in g["parts"]})
    wipes = wipe_files(kit, stage)
    if plan["verdict"] == "B":
        wipes.update(zero_files(kit, stage, kit["classes"]["slot_b"]))
    m = Mtk(a, kit)
    after = Path(a.work) / "after.bin"
    if after.exists():
        after.unlink()
    st = {"flashed_plan": plan["verdict"], "with_preloader": bool(a.with_preloader), "time": time.strftime("%F %T")}
    if plan["verdict"] == "A":
        sd = stage / "write"
        shutil.rmtree(sd, ignore_errors=True)
        sd.mkdir()
        for name, p in list(images.items()) + list(wipes.items()):
            if name in kit["classes"]["unit_private"] or name in kit["classes"]["untouched"]:
                die("guard: refusing to write %s" % name)
            shutil.copyfile(p, sd / ("%s.%s" % (name, a.ext)))
        write = ("write_dir", {"dir": sd})
    else:
        dest = Path(a.work) / "composed_flash.bin"
        if not a.dry_run:
            st["composed_sha256"] = compose(kit, fb, dest, images, wipes, lay)
        write = ("write_flash", {"file": dest})
    write_json(Path(a.work) / "flash_state.json", st)
    steps = [write]
    if a.with_preloader:
        for pt, fn in (("boot1", "preloader_mmcblk0boot0.bin"), ("boot2", "preloader_mmcblk0boot1.bin")):
            steps.append(("write_preloader", {"file": stage_preloader(kit, Path(a.work), fn), "parttype": pt}))
    steps.append(("read_flash", {"file": after}))
    need_unit("STEP 2: write the firmware, then read the whole unit back (one session, about 40 minutes)", a.dry_run)
    rc = m.session(steps, owned=[Path(a.work)])
    if a.dry_run:
        return 0
    if not (after.exists() and after.stat().st_size == fb.stat().st_size):
        # Do not fall through into a fresh read-back session: it would wait for the unit and catch the
        # human's next replug, spending 20 minutes reading a half-written unit.
        print("\nmtkclient stopped before the write and read-back finished (exit %d; log in %s)."
              % (rc, Path(a.work) / "logs"))
        print("The unit may be half-written: do NOT boot it. Its own backup is safe and nothing per-unit was touched.")
        print("Next: unplug the speaker, then run the same `flash --backup ... --yes` again (it starts over and")
        print("waits for the replug). Twice failing: docs/07-troubleshooting.md, or `restore`.")
        return 6
    print("\nWrite finished. Checking the read-back ...")
    a.reuse = True
    return cmd_verify_flash(a, kit)


def stage_preloader(kit, work, fn):
    meta = kit["preloader"][fn]
    dst = work / "stage" / fn
    with gzip.open(KIT / meta["file"], "rb") as s, open(dst, "wb") as o:
        shutil.copyfileobj(s, o)
    if sha256_file(dst) != meta["sha256"]:
        die("preloader image damaged")
    return dst


def cmd_verify_flash(a, kit):
    info, fb = load_backup(a.backup, kit)
    plan = read_json(Path(a.work) / "plan.json")
    fs = read_json(Path(a.work) / "flash_state.json") if (Path(a.work) / "flash_state.json").exists() else {}
    m = Mtk(a, kit)
    after = Path(a.work) / "after.bin"
    if not a.reuse or not after.exists():
        need_unit("STEP 3: read the unit back to prove what was written", a.dry_run)
        if after.exists():
            after.unlink()
        m.session([("read_flash", {"file": after})], owned=[Path(a.work)])
    if a.dry_run:
        return 0
    if not after.exists() or after.stat().st_size != fb.stat().st_size:
        die("read-back is incomplete (replug in download mode and run verify-flash again)")
    lay = {k: list(v) for k, v in plan["layout"].items()}
    fails, passes = [], []
    def check(label, cond):
        (passes if cond else fails).append(label)
    ver = fs.get("flashed_plan", plan["verdict"])
    if fs.get("composed_sha256"):
        check("whole disk equals the composed image", sha256_file(after) == fs["composed_sha256"])
    pg = read_flash_gpt(after)
    check("partition table is the planned one", pg["ok"] and
          {p["name"]: [p["start"], p["sectors"]] for p in pg["parts"]} == lay)
    for n in kit["classes"]["unit_private"] + kit["classes"]["untouched"]:
        if n in lay:
            s0, l0 = lay[n]
            check("%-10s unchanged (per-unit/untouched)" % n, slice_sha(fb, s0, l0) == slice_sha(after, s0, l0))
    for n in kit["classes"]["flash"]:
        s0, l0 = lay[n]
        meta = kit["images"][n]
        check("%-10s equals the kit image" % n, sha256_file(after, s0 * SECTOR, meta["bytes"]) == meta["sha256"])
    for n in (kit["classes"]["slot_b"] if ver == "B" else []):
        s0, l0 = lay[n]
        check("%-10s cleared (unused slot b)" % n, sha256_file(after, s0 * SECTOR, l0 * SECTOR) ==
              hashlib.sha256(b"\0" * (l0 * SECTOR)).hexdigest())
    ref = {p["name"]: p for p in kit["layout"]}
    for n in kit["classes"]["wipe"]:
        s0, l0 = lay[n]
        # same amount wipe_files() writes
        z = min(ref[n]["sectors"] * SECTOR, kit["wipe_bytes"].get(n, ref[n]["sectors"] * SECTOR), l0 * SECTOR)
        check("%-10s wiped" % n, sha256_file(after, s0 * SECTOR, z) == hashlib.sha256(b"\0" * z).hexdigest())
    for line in passes:
        print("  PASS", line)
    for line in fails:
        print("  FAIL", line)
    write_json(Path(a.work) / "verify_flash.json", {"pass": passes, "fail": fails, "time": time.strftime("%F %T")})
    print("\n" + ("verify-flash: ALL PASS. Unplug, connect power, then the USB cable without any button "
                  "(first boot takes up to 10 minutes)." if not fails else
                  "verify-flash: %d FAIL. Do not give up the backup. See docs/07-troubleshooting.md; "
                  "re-run `flash` once, or `restore`." % len(fails)))
    return 0 if not fails else 4


def find_adb():
    adb = shutil.which("adb")
    if adb:
        return adb
    homes = [os.environ.get("ANDROID_HOME"), os.environ.get("ANDROID_SDK_ROOT"),
             str(Path.home() / "Library/Android/sdk"), str(Path.home() / "Android/Sdk"),
             str(Path.home() / "AppData/Local/Android/Sdk")]
    for h in filter(None, homes):
        for name in ("adb", "adb.exe"):
            p = Path(h) / "platform-tools" / name
            if p.exists():
                return str(p)
    return None


def cmd_verify_boot(a, kit):
    adb = find_adb()
    if not adb:
        die("adb not found (install Android platform-tools, or put adb on PATH; see docs/01-install.md)")
    def sh(cmd):
        return subprocess.run([adb] + cmd, capture_output=True, text=True, timeout=120)
    def prop(k):
        return sh(["shell", "getprop", k]).stdout.strip()
    ok = True
    for k, want in kit["expect_after_boot"].items():
        got = prop(k)
        good = want in got
        ok &= good
        print("  %s %-34s %s" % ("PASS" if good else "FAIL", k, got))
    uid = sh(["shell", "id", "-u"]).stdout.strip()
    print("  %s adb shell is root (uid %s)" % ("PASS" if uid == "0" else "FAIL", uid))
    ok &= uid == "0"
    if a.backup and uid == "0":
        info, fb = load_backup(a.backup, kit)
        ref = {p["name"]: p for p in kit["layout"]}
        for n in kit["classes"]["unit_private"]:
            if n not in ref or n not in info["private_fingerprint"]:
                continue
            h = subprocess.run([adb, "exec-out", "dd if=/dev/block/platform/bootdevice/by-name/%s bs=1048576 2>/dev/null" % n],
                               capture_output=True, timeout=300).stdout
            good = hashlib.sha256(h).hexdigest() == info["private_fingerprint"][n]
            ok &= good
            print("  %s %-10s still identical to the unit's own backup" % ("PASS" if good else "FAIL", n))
    df = sh(["shell", "df", "-h", "/data"]).stdout.strip().splitlines()
    if len(df) >= 2:
        print("  info /data (size used avail):", " ".join(df[-1].split()[1:4]))
    write_json(Path(a.work) / "verify_boot.json", {"ok": bool(ok), "time": time.strftime("%F %T")})
    print("\n" + ("verify-boot: ALL PASS" if ok else "verify-boot: something is off, see docs/05-first-boot.md"))
    return 0 if ok else 5


# Xiaomi's first-boot setup (com.xiaomi.mico.provision: terms -> Wi-Fi -> "scan with the Xiaomi app to add this
# speaker") stops a freshly flashed speaker until someone signs in. When it finishes it sets secure "initialized"
# = 1 and disables its own home screen; doing the same while nobody is signed in lets the speaker start straight
# to its home screen. Xiaomi's privacy consent is left unset: whoever signs in later agrees then.
SKIP_LOGIN = ("if [ \"$(settings get secure initialized)\" = 1 ]; then echo already; "
              "elif dumpsys account | grep -q 'Account {name=.*type=com.xiaomi}'; then echo signed-in; "
              "else settings put secure initialized 1; settings put global device_provisioned 1; "
              "settings put secure user_setup_complete 1; "
              "pm disable com.xiaomi.mico.provision/.DefaultActivity >/dev/null; "
              "am force-stop com.xiaomi.mico.provision; "
              "am start -a android.intent.action.MAIN -c android.intent.category.HOME >/dev/null; echo skipped; fi")
UNDO_SKIP_LOGIN = ("settings delete secure initialized >/dev/null; settings put global device_provisioned 0; "
                   "settings put secure user_setup_complete 0; "
                   "pm enable com.xiaomi.mico.provision/.DefaultActivity >/dev/null; "
                   "am start -a android.intent.action.MAIN -c android.intent.category.HOME >/dev/null; echo restored")


def cmd_skip_login(a, kit):
    adb = find_adb()
    if not adb:
        die("adb not found (install Android platform-tools, or put adb on PATH; see docs/01-install.md)")
    def sh(cmd):
        return subprocess.run([adb, "shell", cmd], capture_output=True, text=True, timeout=60).stdout.strip()
    if sh("id -u") != "0":
        die("adb shell is not root: run this on the flashed ROM after `verify-boot` passed")
    if "mico.provision" not in sh("pm list packages com.xiaomi.mico.provision"):
        die("this system has no Xiaomi first-boot setup (com.xiaomi.mico.provision); nothing to do")
    if a.undo:
        out = sh(UNDO_SKIP_LOGIN)
        print("Xiaomi's first-boot setup is back on screen (terms, Wi-Fi, scan to add the speaker)." if "restored" in out
              else "could not restore it: %s" % out)
        return 0 if "restored" in out else 7
    out = sh(SKIP_LOGIN)
    msg = {"skipped": "done: the speaker now starts without the Xiaomi sign-in. Sign in later with "
                      "`skip-login --undo` (or 「登录小米账号」 in the companion app).",
           "already": "nothing to do: the Xiaomi setup has already been completed on this speaker.",
           "signed-in": "nothing to do: a Xiaomi account is already signed in on this speaker."}
    print(msg.get(out, "unexpected answer from the speaker: %s" % out))
    return 0 if out in msg else 7


def cmd_report(a, kit):
    """A report that is safe to send back: no serial numbers, MAC addresses or per-unit data."""
    info, fb = load_backup(a.backup, kit)
    w = Path(a.work)
    L = ["LX04 flash report  (kit %s, made %s)" % (kit["kit_version"], time.strftime("%F %T")), ""]
    g = info["gpt"]
    L.append("unit disk: %d sectors (reference %d)" % (g["disk_sectors"], kit["device"]["disk_sectors"]))
    L.append("unit partition table:")
    for p in sorted(g["parts"], key=lambda x: x["start"]):
        L.append("  %-10s start=%-8d sectors=%d" % (p["name"], p["start"], p["sectors"]))
    for n in ("preloader_mmcblk0boot0.bin", "preloader_mmcblk0boot1.bin"):
        L.append("%s identical to reference: %s" % (n, info.get(n) == kit["preloader"][n]["sha256"]))
    for f in ("plan.json", "flash_state.json", "verify_flash.json", "verify_boot.json"):
        if (w / f).exists():
            d = read_json(w / f)
            d.pop("backup_flash_sha256", None)
            L += ["", "--- " + f, json.dumps(d, indent=1, ensure_ascii=False)]
    L += ["", "Add by hand: what the screen showed at first boot, the sticker on the speaker's base (model only, no serial),",
          "and anything unusual. Do NOT attach the backup folder."]
    (w / "report.txt").write_text("\n".join(L) + "\n", encoding="utf-8")
    print("\n".join(L))
    print("\nsaved:", w / "report.txt")
    return 0


def cmd_restore(a, kit):
    info, fb = load_backup(a.backup, kit)
    print("This writes the unit's original contents (flash.bin) back, undoing the flash.")
    if not a.dry_run and not ask("Restore the original firmware now?", a.yes):
        die("not confirmed", 1)
    m = Mtk(a, kit)
    back = Path(a.work) / "restored.bin"
    if back.exists() and not a.dry_run:
        back.unlink()
    steps = [("write_flash", {"file": fb})]
    if a.with_preloader:
        for pt, fn in (("boot1", "preloader_mmcblk0boot0.bin"), ("boot2", "preloader_mmcblk0boot1.bin")):
            if (Path(a.backup) / fn).exists():
                steps.append(("write_preloader", {"file": Path(a.backup) / fn, "parttype": pt}))
    steps.append(("read_flash", {"file": back}))
    need_unit("RESTORE: write the unit's own backup back, then read it back to compare (one session)", a.dry_run)
    m.session(steps, owned=[Path(a.work)])
    if a.dry_run:
        return 0
    good = back.exists() and sha256_file(back) == info["flash_sha256"]
    print("\nrestore: %s" % ("the unit is byte-identical to the backup again." if good else
          "the read-back differs from the backup. Run restore again (see docs/06-recovery.md)."))
    return 0 if good else 4


def main():
    kit = load_kit()
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--work", default="work", help="working folder (default ./work, needs ~12 GB free)")
    ap.add_argument("--mtk", help="mtkclient command, e.g. 'python3 /path/to/mtkclient/mtk.py'")
    ap.add_argument("--mtk-extra", help="extra arguments appended to every mtk call")
    ap.add_argument("--dry-run", action="store_true", help="print the mtk commands, do not run them")
    ap.add_argument("--no-root", action="store_true", help="macOS: do not run mtkclient as root (it then cannot "
                    "reach the speaker unless this whole tool already runs as root)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("doctor"); p.add_argument("--quick", action="store_true", help="skip hashing the big images")
    p = sub.add_parser("backup"); p.add_argument("--out", required=True); p.add_argument("--once", action="store_true")
    p = sub.add_parser("check-backup"); p.add_argument("--backup", required=True)
    p = sub.add_parser("plan"); p.add_argument("--backup", required=True)
    p.add_argument("--allow-extra"); p.add_argument("--allow-untouched-move", action="store_true")
    p = sub.add_parser("flash"); p.add_argument("--backup", required=True); p.add_argument("--yes", action="store_true")
    p.add_argument("--with-preloader", action="store_true"); p.add_argument("--ext", default="bin")
    p = sub.add_parser("verify-flash"); p.add_argument("--backup", required=True); p.add_argument("--reuse", action="store_true")
    p = sub.add_parser("verify-boot"); p.add_argument("--backup")
    p = sub.add_parser("report"); p.add_argument("--backup", required=True)
    p = sub.add_parser("restore"); p.add_argument("--backup", required=True); p.add_argument("--yes", action="store_true")
    p.add_argument("--with-preloader", action="store_true")
    p = sub.add_parser("skip-login", help="optional: start without the Xiaomi account sign-in")
    p.add_argument("--undo", action="store_true", help="bring the Xiaomi first-boot setup back (to sign in)")
    a = ap.parse_args()
    fn = {"doctor": cmd_doctor, "backup": cmd_backup, "check-backup": cmd_check_backup, "plan": cmd_plan,
          "flash": cmd_flash, "verify-flash": cmd_verify_flash, "verify-boot": cmd_verify_boot,
          "report": cmd_report, "restore": cmd_restore, "skip-login": cmd_skip_login}[a.cmd]
    sys.exit(fn(a, kit))


if __name__ == "__main__":
    main()
