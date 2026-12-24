"""Make launcher/src/cn_menu_label.bin: the Chinese label for the dialogue box's glossary hint
(the triangle button's 字引き), which the Chinese translation patch leaves in Japanese.

The hint is a picture in 2d_cf_menu.dds, inside bin/csepar/cse.par. The file made here holds only the
new label's own texture blocks (drawn below, no game data) and where they go; the launcher writes them
over the player's own copy (launcher/src/cn_label.rs), and only if that picture is the expected one.

    python tools/make_menu_label.py <2d_cf_menu.dds, unpacked from cse.par> [--text 词典] [--font x.ttf] [--preview out.png]

Needs Pillow and numpy. The default font is Windows' KaiTi (its strokes match the menu's lettering).

Format (little endian): "KZLB1\\0", u16 number of runs, the SHA-1 of the whole original .dds (20 bytes),
then per run: u32 offset in the .dds, u32 length, the bytes.
"""
import argparse, hashlib, io, struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
X0, Y0, X1, Y1 = 756, 360, 824, 388      # the old label with its outline (whole 4x4 blocks)
CX, CY = 789.5, 373.0                    # its middle
LEVELS = 2                               # mips made anew: smaller ones never show the label

ap = argparse.ArgumentParser()
ap.add_argument("dds"); ap.add_argument("--text", default="词典")
ap.add_argument("--font", default=r"C:\Windows\Fonts\simkai.ttf")
ap.add_argument("--preview")
a = ap.parse_args()
dds = Path(a.dds).read_bytes()
H, W = struct.unpack_from("<II", dds, 12)
assert dds[84:88] == b"DXT5" and (W, H) == (1024, 512), "not the Japanese 2d_cf_menu.dds"


def level(k, data):                      # offset, width, height of a mip
    off = 128
    for i in range(k):
        off += max(1, (W >> i) // 4) * max(1, (H >> i) // 4) * 16
    return off, W >> k, H >> k


def decode(k, data):
    off, w, h = level(k, data)
    head = bytearray(data[:128])
    struct.pack_into("<II", head, 12, h, w)
    struct.pack_into("<I", head, 28, 1)
    return np.array(Image.open(io.BytesIO(bytes(head) + data[off:off + w * h])).convert("RGBA")).astype(np.float64)


def draw():
    k = 8                                # drawn large, then averaged down
    w, h = (X1 - X0) * k, (Y1 - Y0) * k
    size, step = 23.5 * k, 27.0 * k
    font = ImageFont.truetype(a.font, int(size))
    ink = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(ink)
    n = len(a.text)
    for i, c in enumerate(a.text):
        x = (CX - X0) * k + (i - (n - 1) / 2) * step
        l, t, r, b = d.textbbox((0, 0), c, font=font, stroke_width=3)
        d.text((x - (l + r) / 2, (CY - Y0) * k - (t + b) / 2), c, font=font, fill=255, stroke_width=3, stroke_fill=255)
    edge = ink.filter(ImageFilter.GaussianBlur(k * 1.1)).point(lambda v: min(255, v * 9))
    small = lambda im: np.array(im.resize((X1 - X0, Y1 - Y0), Image.BOX)).astype(np.float64) / 255
    white, dark = small(ink), small(edge) * 0.5
    alpha = white + dark * (1 - white)
    col = np.where(alpha > 0, (white * 255 + (alpha - white) * 14) / np.maximum(alpha, 1e-6), 14)
    return np.dstack([col, col, col, alpha * 255])


def block(px):                           # 4x4 RGBA -> 16 bytes of DXT5
    al = px[..., 3].reshape(16)
    a0, a1 = int(round(al.max())), int(round(al.min()))
    pal = np.array([a0, a1] + [((7 - i) * a0 + i * a1) / 7 for i in range(1, 7)]) if a0 > a1 else np.array([a0] * 8)
    bits = 0
    for i, v in enumerate(al):
        bits |= int(np.abs(pal - v).argmin()) << (3 * i)
    rgb = px[..., :3].reshape(16, 3)
    seen = rgb[al > 4] if (al > 4).any() else rgb
    lum = seen.sum(1)
    q = lambda c: (int(round(c[0] * 31 / 255)) << 11) | (int(round(c[1] * 63 / 255)) << 5) | int(round(c[2] * 31 / 255))
    c0, c1 = q(seen[lum.argmax()]), q(seen[lum.argmin()])
    if c0 < c1:
        c0, c1 = c1, c0
    un = lambda c: np.array([(c >> 11) * 255 / 31, (c >> 5 & 63) * 255 / 63, (c & 31) * 255 / 31])
    p = np.array([un(c0), un(c1), (2 * un(c0) + un(c1)) / 3, (un(c0) + 2 * un(c1)) / 3])
    idx = 0
    if c0 != c1:
        for i, v in enumerate(rgb):
            idx |= int(((p - v) ** 2).sum(1).argmin()) << (2 * i)
    return bytes([a0, a1]) + bits.to_bytes(6, "little") + struct.pack("<HHI", c0, c1, idx)


out, runs = bytearray(dds), []
new = decode(0, dds)
new[Y0:Y1, X0:X1] = draw()
for k in range(LEVELS):
    off, w, h = level(k, dds)
    s = 1 << k
    img = decode(k, dds)
    bx0, by0, bx1, by1 = X0 // (4 * s), Y0 // (4 * s), -(-X1 // (4 * s)), -(-Y1 // (4 * s))
    for y in range(Y0 // s, -(-Y1 // s)):
        for x in range(X0 // s, -(-X1 // s)):
            px = new[y * s:(y + 1) * s, x * s:(x + 1) * s].reshape(-1, 4)
            al = px[:, 3].sum()
            img[y, x, 3] = al / len(px)
            img[y, x, :3] = (px[:, :3] * px[:, 3:]).sum(0) / al if al else 14
    for by in range(by0, by1):
        row = b"".join(block(img[by * 4:by * 4 + 4, bx * 4:bx * 4 + 4]) for bx in range(bx0, bx1))
        o = off + (by * (w // 4) + bx0) * 16
        out[o:o + len(row)] = row
        runs.append((o, row))

blob = b"KZLB1\0" + struct.pack("<H", len(runs)) + hashlib.sha1(dds).digest()
blob += b"".join(struct.pack("<II", o, len(r)) + r for o, r in runs)
dst = ROOT / "launcher/src/cn_menu_label.bin"
dst.write_bytes(blob)
print(f"{dst.name}: {len(blob)} bytes, {len(runs)} runs; picture {hashlib.sha1(dds).hexdigest()} -> {hashlib.sha1(out).hexdigest()}")
if a.preview:
    sheet = Image.new("RGB", (96 * 8, 64 * 8 * 2 + 256), (60, 60, 90))
    y = 0
    for data in (dds, bytes(out)):
        im = Image.fromarray(decode(0, data).astype(np.uint8)).crop((744, 344, 840, 408))
        bg = Image.new("RGBA", im.size, (60, 60, 90, 255)); bg.alpha_composite(im)
        sheet.paste(bg.convert("RGB").resize((768, 512), Image.BICUBIC), (0, y)); y += 512
    for i, k in enumerate((1,)):
        im = Image.fromarray(decode(k, bytes(out)).astype(np.uint8)).crop([v >> k for v in (744, 344, 840, 408)])
        bg = Image.new("RGBA", im.size, (60, 60, 90, 255)); bg.alpha_composite(im)
        sheet.paste(bg.convert("RGB").resize((384, 256), Image.BICUBIC), (384 * i, y))
    sheet.save(a.preview)
