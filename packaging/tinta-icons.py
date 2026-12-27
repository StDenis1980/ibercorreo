#!/usr/bin/env python3
"""Tinta Office app icons (the "azulejo" tile): one source for every icon file of the five apps.

The tile is an ivory rounded square (white fading to ivory) with a shaded quarter circle in each corner, like a glazed wall
tile, and the app's glyph in the middle. The suite mark carries all four office app colours.
Original artwork for Tinta Office, MIT OR Apache-2.0 like the code.

    python3 packaging/tinta-icons.py preview DIR            # every icon, every size, into DIR
    python3 packaging/tinta-icons.py apply REPO KIND BASE   # rewrite REPO/assets/app-icon

KIND is pdf, texto, calculo, presenta, correo or suite. Needs cairosvg and Pillow.
"""
import io
import os
import struct
import sys

import cairosvg
from PIL import Image

IVORY = "#F3EDE1"
INK = "#1E2547"
COLORS = {"pdf": "#B03A2E", "texto": "#2D4BA0", "calculo": "#4F7A28", "presenta": "#C7780F", "correo": "#1F7A8C"}
SLUG = {"suite": "tinta-office", "pdf": "tinta-pdf", "texto": "tinta-texto", "calculo": "tinta-calculo", "presenta": "tinta-presenta", "correo": "tinta-correo"}
SMALL_MAX = 32  # sizes up to this use the simplified tile
LINUX_BODY = 0.8125  # share of the canvas the tile fills in the Linux icon theme (13/16)


def glyph(kind, small):
    c = COLORS.get(kind, INK)
    if kind == "suite":
        # An ink drop ("tinta" is Spanish for ink), with a glint at the large sizes.
        if small:
            return f'<path d="M50 26 C50 26 33 45 33 56.5 A17 17 0 0 0 67 56.5 C67 45 50 26 50 26 Z" fill="{c}"/>'
        return (f'<path d="M50 29 C50 29 35.5 46 35.5 56 A14.5 14.5 0 0 0 64.5 56 C64.5 46 50 29 50 29 Z" fill="{c}"/>'
                f'<path d="M43.5 55 A7 7 0 0 0 48 62" fill="none" stroke="{IVORY}" stroke-width="2.6" stroke-linecap="round"/>')
    if kind == "pdf":
        if small:
            return f'<path d="M35 31 L54 31 L65 42 L65 69 L35 69 Z" fill="{c}"/>'
        return f'<path d="M39 35 L53 35 L61 43 L61 65 L39 65 Z" fill="{c}"/><path d="M53 35 L53 43 L61 43 Z" fill="#E7B3AB"/>'
    if kind == "texto":
        if small:
            return "".join(f'<rect x="34" y="{y}" width="{w}" height="8" rx="2" fill="{c}"/>' for y, w in [(33, 32), (46, 32), (59, 21)])
        return "".join(f'<rect x="37" y="{y}" width="{w}" height="4.5" rx="2.25" fill="{c}"/>' for y, w in [(37, 26), (45, 26), (53, 26), (61, 16)])
    if kind == "calculo":
        if small:
            return "".join(f'<rect x="{x}" y="{y}" width="13" height="13" rx="2" fill="{c}"/>' for y in (35, 52) for x in (35, 52))
        return (f'<rect x="37.5" y="37.5" width="25" height="25" rx="3" fill="none" stroke="{c}" stroke-width="3"/>'
                f'<path d="M37.5 46 H62.5 M37.5 54 H62.5 M46 37.5 V62.5 M54 37.5 V62.5" stroke="{c}" stroke-width="2.5"/>'
                f'<rect x="37.5" y="37.5" width="25" height="8.5" fill="{c}"/>')
    if kind == "presenta":
        if small:
            return f'<path d="M40 33 L64 50 L40 67 Z" fill="{c}" stroke="{c}" stroke-width="4" stroke-linejoin="round"/>'
        return f'<path d="M44 39 L60 50 L44 61 Z" fill="{c}" stroke="{c}" stroke-width="3" stroke-linejoin="round"/>'
    if kind == "correo":
        if small:
            return (f'<rect x="32" y="35" width="36" height="30" rx="3" fill="{c}"/>'
                    f'<path d="M34 38 L50 52 L66 38" fill="none" stroke="{IVORY}" stroke-width="4" stroke-linejoin="round" stroke-linecap="round"/>')
        return (f'<rect x="36" y="39" width="28" height="22" rx="2.5" fill="{c}"/>'
                f'<path d="M38 41.5 L50 51 L62 41.5" fill="none" stroke="{IVORY}" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round"/>')
    raise ValueError(kind)


def _shade(hexc, f):
    return "#%02X%02X%02X" % tuple(round(int(hexc[i:i + 2], 16) * f) for i in (1, 3, 5))


def _tint(hexc, f):
    return "#%02X%02X%02X" % tuple(round(int(hexc[i:i + 2], 16) + (255 - int(hexc[i:i + 2], 16)) * f) for i in (1, 3, 5))


def icon_gradient(kind, small, uid, standalone):
    """The website's tile: ivory fading from white at the top, corner quarters shaded
    from a darker centre to a lighter rim, no outline. Same glyph as the flat tile."""
    corner_c = [COLORS["pdf"], COLORS["texto"], COLORS["calculo"], COLORS["presenta"]] if kind == "suite" else [COLORS[kind]] * 4
    r = 24 if small else 34
    k = 1.15 if small else 1.25
    rx = 112 / 5.12
    corners = [(0, 0), (100, 0), (0, 100), (100, 100)]
    defs = "".join(
        f'<radialGradient id="k-{uid}-{i}" cx="{x}" cy="{y}" r="{r}" gradientUnits="userSpaceOnUse">'
        f'<stop offset="0" stop-color="{_shade(cc, .88)}"/><stop offset=".7" stop-color="{cc}"/>'
        f'<stop offset="1" stop-color="{_tint(cc, .35)}"/></radialGradient>' for i, ((x, y), cc) in enumerate(zip(corners, corner_c)))
    dots = "".join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="url(#k-{uid}-{i})"/>' for i, (x, y) in enumerate(corners))
    ns = ' xmlns="http://www.w3.org/2000/svg"' if standalone else ""
    return (f'<svg{ns} viewBox="0 0 512 512"><g transform="scale(5.12)">'
            f'<defs><clipPath id="c-{uid}"><rect width="100" height="100" rx="{rx:.3f}"/></clipPath>'
            f'<linearGradient id="bg-{uid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/>'
            f'<stop offset="1" stop-color="{IVORY}"/></linearGradient>{defs}</defs>'
            f'<rect width="100" height="100" rx="{rx:.3f}" fill="url(#bg-{uid})"/>'
            f'<g clip-path="url(#c-{uid})">{dots}</g>'
            f'<g transform="translate(50 50) scale({k}) translate(-50 -50)">{glyph(kind, small)}</g></g></svg>')


def icon(kind, small=False, uid=None, standalone=True):
    """The full-bleed tile in a 512 viewBox (rx 112), in the website's gradient style.

    `small` is the variant for 32 px and below: smaller corners and a bolder glyph."""
    uid = uid or f"{kind}{'-s' if small else ''}"
    return icon_gradient(kind, small, uid, standalone)


def render(svg, size):
    return Image.open(io.BytesIO(cairosvg.svg2png(bytestring=svg.encode(), output_width=size, output_height=size))).convert("RGBA")


def tile(kind, size):
    """Full bleed (Windows), the simplified tile at small sizes."""
    return render(icon(kind, small=size <= SMALL_MAX), size)


def linux(kind, size):
    """For Linux icon themes: the tile with a transparent margin, like the other apps' icons.

    Desktop icons on Linux are not full bleed: a square app icon fills about 13/16 of the
    canvas (LibreOffice, Papirus), so a full-bleed tile looks larger than its neighbours in
    menus, panels and docks. The body is LINUX_BODY of the canvas, at least 1 px of margin."""
    margin = max(1, round(size * (1 - LINUX_BODY) / 2)) if size > SMALL_MAX else max(1, round(size / 16))
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    body = size - 2 * margin
    canvas.alpha_composite(tile(kind, body), (margin, margin))
    return canvas


def linux_svg(kind):
    """The scalable Linux icon: the master tile shrunk to LINUX_BODY and centred."""
    off = 512 * (1 - LINUX_BODY) / 2
    inner = icon(kind, standalone=False)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">'
            f'<g transform="translate({off:g} {off:g}) scale({LINUX_BODY:g})">{inner}</g></svg>')


def mac(kind, size):
    """On Apple's grid: an 824/1024 body centred on a transparent canvas."""
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    body = round(size * 824 / 1024)
    off = (size - body) // 2
    canvas.alpha_composite(tile(kind, body), (off, off))
    return canvas


def png_bytes(im):
    buf = io.BytesIO()
    im.save(buf, "PNG")
    return buf.getvalue()


def write_ico(path, kind):
    """A Windows .ico of PNG-compressed entries, 16-256 px (Vista and later read these)."""
    sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
    blobs = [png_bytes(tile(kind, s)) for s in sizes]
    head = struct.pack("<HHH", 0, 1, len(blobs))
    entries, offset = b"", 6 + 16 * len(blobs)
    for s, b in zip(sizes, blobs):
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), offset)
        offset += len(b)
    with open(path, "wb") as f:
        f.write(head + entries + b"".join(blobs))


def apply(repo, kind, base):
    """Rewrite the app icon files that REPO/assets/app-icon already has, keeping their names."""
    d = os.path.join(repo, "assets", "app-icon")
    app_id = os.environ.get("ICON_APP_ID", f"ai.storyteller.{base}")
    done = []

    def out(rel, write):
        path = os.path.join(d, rel)
        if os.path.exists(path):
            write(path)
            done.append(rel)

    def text(content):
        return lambda p: open(p, "w").write(content + "\n")

    out(f"{base}.svg", text(icon(kind)))
    out(f"{base}-small.svg", text(icon(kind, small=True)))
    # PdfCraft's 1024 PNG sits on Apple's grid; the other apps' 1024 PNG is full bleed.
    out(f"{base}-1024.png", lambda p: (mac if base == "pdfcraft" else tile)(kind, 1024).save(p))
    out(f"{base}-macos-512.png", lambda p: mac(kind, 512).save(p))
    out(f"{base}.icns", lambda p: mac(kind, 1024).save(p))
    out(f"{base}.ico", lambda p: write_ico(p, kind))
    for s in (16, 24, 32, 48, 64, 128, 256, 512):
        out(f"hicolor/{s}x{s}/apps/{app_id}.png", lambda p, s=s: linux(kind, s).save(p))
    out(f"hicolor/scalable/apps/{app_id}.svg", text(linux_svg(kind)))
    return done


def preview(out_dir):
    for kind, slug in SLUG.items():
        d = os.path.join(out_dir, slug)
        os.makedirs(d, exist_ok=True)
        open(os.path.join(d, f"{slug}.svg"), "w").write(icon(kind) + "\n")
        open(os.path.join(d, f"{slug}-small.svg"), "w").write(icon(kind, small=True) + "\n")
        for s in (16, 24, 32, 48, 64, 128, 256, 512, 1024):
            tile(kind, s).save(os.path.join(d, f"{slug}-{s}.png"))
        write_ico(os.path.join(d, f"{slug}.ico"), kind)
        mac(kind, 1024).save(os.path.join(d, f"{slug}.icns"))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "preview":
        preview(sys.argv[2])
    elif len(sys.argv) == 5 and sys.argv[1] == "apply":
        for rel in apply(sys.argv[2], sys.argv[3], sys.argv[4]):
            print("wrote", rel)
    else:
        sys.exit(__doc__)
