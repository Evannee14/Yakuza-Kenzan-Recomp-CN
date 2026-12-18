#!/usr/bin/env python3
"""Text patches: a fan translation's in-program text, as byte replacements over the original
executable and minigame modules, applied by the engine while the game loads (PS3_TEXT_PATCH).

Why: a translation that changes only DATA in EBOOT.BIN and the minigame .sprx (Kenzan's Chinese
patch: 16 KB of strings in the EBOOT's read-only data, ~2 KB in five minigames; no code) runs on
the Japanese lift unchanged. Its executables are encrypted with retail keys, so the launcher cannot
unwrap them at install time; this file carries just the changed bytes instead, and the engine
writes them over the Japanese executable (any frame rate's: the frame-rate patches touch code
only) and over each minigame image as it is loaded. Every entry carries the original bytes too:
the engine skips an entry whose original bytes are not there, so a patch never writes over code
it was not made for.

File format (text, UTF-8, '#' starts a comment):
    kenzan-text-patch 1
    [EBOOT]                      the main executable: addresses are guest addresses
    10065ec0 <orig hex> <new hex>
    [mng_mahjong_ps3_release_masspro]   a module, by file name without extension: addresses are
    00105ae0 <orig hex> <new hex>       offsets in its image (lift_prx.py: segment 0 at offset 0)

    python -I tools/text_patch.py make --jp-elf jp.elf --cn-elf cn.elf \\
        [--prx JP.prx CN.prx NAME]... [--prx-dir DIR] [--credit TEXT] --out PATCH
        --prx-dir: every jp_<name>.prx with a cn_<name>.prx beside it (the PS3 PKG project's work/prx)
    python -I tools/text_patch.py apply PATCH IN.elf OUT.elf      the [EBOOT] section, to a file
    python -I tools/text_patch.py check PATCH FILE [SECTION]      how many entries fit FILE
"""
import argparse
import hashlib
import os
import struct
import sys

MAGIC = "kenzan-text-patch 1"
GAP = 8   # equal bytes between two changes that still make one entry


# ---- ELF ----------------------------------------------------------------------------------------
def loads(d):
    """[(p_offset, p_vaddr, p_filesz)] of the PT_LOAD segments of a big-endian ELF64."""
    po = struct.unpack_from(">Q", d, 0x20)[0]
    ent, num = struct.unpack_from(">HH", d, 0x36)
    out = []
    for i in range(num):
        t, fl, off, va, pa, fsz, msz, al = struct.unpack_from(">IIQQQQQQ", d, po + i * ent)
        if t == 1 and fsz:
            out.append((off, va, fsz))
    return out


def va_to_off(segs, va, n):
    for off, sva, fsz in segs:
        if sva <= va and va + n <= sva + fsz:
            return off + va - sva
    return None


def prx_reloc_targets(d):
    """Image offsets (lift_prx.py's layout) every SCE_PPURELA relocation writes, with its width."""
    po = struct.unpack_from(">Q", d, 0x20)[0]
    ent, num = struct.unpack_from(">HH", d, 0x36)
    seg_va, rela = [], None
    for i in range(num):
        t, fl, off, va, pa, fsz, msz, al = struct.unpack_from(">IIQQQQQQ", d, po + i * ent)
        if t == 1:
            seg_va.append(va)
        elif t == 0x700000A4:
            rela = (off, fsz)
    width = {1: 4, 4: 2, 5: 2, 6: 2, 10: 4, 38: 8, 44: 8, 57: 2}
    out = set()
    if rela:
        ro, rsz = rela
        for i in range(rsz // 24):
            o = ro + i * 24
            offset = struct.unpack_from(">Q", d, o)[0]
            index_addr = d[o + 11]
            rtype = struct.unpack_from(">I", d, o + 12)[0]
            target = seg_va[index_addr] + offset
            out.update(range(target, target + width.get(rtype, 8)))
    return out


# ---- diff ---------------------------------------------------------------------------------------
def runs(a, b, base):
    """[(addr, orig, new)]: the differing bytes of two equal-length buffers, near runs merged."""
    out, i, n = [], 0, len(a)
    while i < n:
        if a[i] == b[i]:
            i += 1
            continue
        s = last = i
        while i < n and i - last <= GAP:
            if a[i] != b[i]:
                last = i
            i += 1
        out.append((base + s, a[s:last + 1], b[s:last + 1]))
    return out


def diff_elf(jp, cn, what):
    sj, sc = loads(jp), loads(cn)
    if [(v, f) for _, v, f in sj] != [(v, f) for _, v, f in sc]:
        raise SystemExit(f"{what}: the two files have different segments: not a text-only translation")
    out = []
    for (oj, va, fsz), (oc, _, _) in zip(sj, sc):
        out += runs(jp[oj:oj + fsz], cn[oc:oc + fsz], va)
    return out


# ---- the file -----------------------------------------------------------------------------------
def write_patch(path, sections, credit):
    lines = [MAGIC]
    for c in credit:
        lines.append("# " + c)
    for name, entries in sections:
        lines.append("")
        lines.append(f"[{name}]")
        for addr, o, n in entries:
            lines.append(f"{addr:08x} {o.hex()} {n.hex()}")
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")


def read_patch(path):
    """{section: [(addr, orig, new)]}"""
    out, cur = {}, None
    with open(path, encoding="utf-8") as f:
        first = f.readline().strip()
        if first != MAGIC:
            raise SystemExit(f"{path}: not a text patch (first line {first!r})")
        for ln, line in enumerate(f, 2):
            line = line.split("#", 1)[0].strip()
            if not line:
                continue
            if line.startswith("["):
                cur = line.strip("[]")
                out.setdefault(cur, [])
                continue
            a, o, n = line.split()
            o, n = bytes.fromhex(o), bytes.fromhex(n)
            if cur is None or len(o) != len(n):
                raise SystemExit(f"{path}:{ln}: bad entry")
            out[cur].append((int(a, 16), o, n))
    return out


# ---- commands -----------------------------------------------------------------------------------
def cmd_make(a):
    jp, cn = open(a.jp_elf, "rb").read(), open(a.cn_elf, "rb").read()
    sections = [("EBOOT", diff_elf(jp, cn, "EBOOT"))]
    pairs = list(a.prx or [])
    if a.prx_dir:
        for f in sorted(os.listdir(a.prx_dir)):
            if f.startswith("jp_") and f.endswith(".prx"):
                c = os.path.join(a.prx_dir, "cn_" + f[3:])
                if os.path.isfile(c):
                    pairs.append((os.path.join(a.prx_dir, f), c, f[3:-4]))
    for pj, pc, name in pairs:
        dj, dc = open(pj, "rb").read(), open(pc, "rb").read()
        e = diff_elf(dj, dc, name)
        if not e:
            continue
        rel = prx_reloc_targets(dj)
        if rel != prx_reloc_targets(dc):
            raise SystemExit(f"{name}: the relocations differ between the two modules")
        for addr, o, n in e:
            hit = [k for k in range(len(o)) if o[k] != n[k] and addr + k in rel]
            if hit:
                raise SystemExit(f"{name}: a changed byte at {addr + hit[0]:#x} is relocated: "
                                 "not plain data, a byte patch cannot carry it")
        sections.append((name, e))
    credit = list(a.credit or [])
    credit.append(f"made from EBOOT sha1 {hashlib.sha1(jp).hexdigest()} -> {hashlib.sha1(cn).hexdigest()}")
    write_patch(a.out, sections, credit)
    for name, e in sections:
        print(f"[{name}] {len(e)} entries, {sum(sum(x != y for x, y in zip(o, n)) for _, o, n in e)} bytes changed")
    print(f"-> {a.out} ({os.path.getsize(a.out)} bytes)")


def apply_eboot(p, d):
    d = bytearray(d)
    segs = loads(d)
    ok = skip = 0
    for addr, o, n in p.get("EBOOT", []):
        off = va_to_off(segs, addr, len(o))
        if off is None or d[off:off + len(o)] != o:
            skip += 1
            continue
        d[off:off + len(n)] = n
        ok += 1
    return bytes(d), ok, skip


def cmd_apply(a):
    p = read_patch(a.patch)
    d, ok, skip = apply_eboot(p, open(a.input, "rb").read())
    if skip:
        raise SystemExit(f"{skip} of {ok + skip} entries do not fit {a.input}: nothing written")
    open(a.output, "wb").write(d)
    print(f"{ok} entries applied -> {a.output} (sha1 {hashlib.sha1(d).hexdigest()})")


def cmd_check(a):
    p = read_patch(a.patch)
    d = open(a.file, "rb").read()
    sec = a.section or "EBOOT"
    if sec == "EBOOT":
        _, ok, skip = apply_eboot(p, d)
    else:   # a raw relocated image (lift_prx.py's <stem>_image.bin)
        ok = skip = 0
        for addr, o, n in p.get(sec, []):
            if d[addr:addr + len(o)] == o:
                ok += 1
            elif d[addr:addr + len(n)] == n:
                ok += 1   # already patched
            else:
                skip += 1
    print(f"[{sec}] {ok} fit, {skip} do not ({a.file})")
    sys.exit(1 if skip else 0)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("make")
    m.add_argument("--jp-elf", required=True)
    m.add_argument("--cn-elf", required=True)
    m.add_argument("--prx", nargs=3, action="append", metavar=("JP", "CN", "NAME"))
    m.add_argument("--prx-dir")
    m.add_argument("--credit", action="append")
    m.add_argument("--out", required=True)
    s = sub.add_parser("apply")
    s.add_argument("patch"); s.add_argument("input"); s.add_argument("output")
    c = sub.add_parser("check")
    c.add_argument("patch"); c.add_argument("file"); c.add_argument("section", nargs="?")
    a = ap.parse_args()
    {"make": cmd_make, "apply": cmd_apply, "check": cmd_check}[a.cmd](a)


if __name__ == "__main__":
    main()
