#!/usr/bin/env python3
"""Tinta Office file-type icons: one coloured page per document type the app opens.

A solid page in the app's colour with the extension in large letters and the app's own azulejo
tile overlapping the lower-right corner. Templates have a second sheet behind them, macro-enabled
files a round "M", slide shows a play mark. Original artwork for Tinta Office, MIT OR Apache-2.0
like the code; the tile comes from packaging/tinta-icons.py.

    python3 packaging/file-icons.py KIND [OUT_DIR]    # default OUT_DIR: assets/file-icons

KIND is pdf, texto, calculo, presenta or correo. Writes, for each extension, <ext>.svg (Linux
scalable icon), <ext>.ico (Windows, 16-256 px) and <ext>.icns (macOS). Needs cairosvg and Pillow.
"""
import importlib.util
import io
import os
import struct
import sys

import cairosvg
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("tinta_icons", os.path.join(HERE, "tinta-icons.py"))
ti = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ti)

IVORY, INK = ti.IVORY, ti.INK
# (extension, flags): T template (second sheet), M macro-enabled (round M), S slide show (play mark)
TYPES = {
    "pdf": [("pdf", "")],
    "texto": [("docx", ""), ("doc", ""), ("docm", "M"), ("dotx", "T"), ("dotm", "TM"), ("dot", "T"),
              ("odt", ""), ("rtf", ""), ("md", ""), ("txt", "")],
    "calculo": [("xlsx", ""), ("xlsm", "M"), ("xlsb", ""), ("ods", ""), ("csv", ""), ("tsv", "")],
    "presenta": [("pptx", ""), ("ppt", ""), ("potx", "T"), ("pot", "T"), ("ppsx", "S"), ("pps", "S"), ("deckcraft", "")],
    "correo": [("eml", ""), ("msg", ""), ("pst", ""), ("ics", ""), ("vcf", "")],
}
PAGE = "M96 40 H318 L416 138 V472 H96 Z"
FOLD = "M318 40 V138 H416 Z"
FONT = "DejaVu Sans,Arial,sans-serif"
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)


def svg(kind, ext, flags, small=False):
    c = ti.COLORS[kind]
    label = ext.upper()[:4] if small else ext.upper()
    fs = min(110 if small else 82, int((310 if small else 290) / (0.8 if small else 0.78) / len(label)))
    back = ""
    if "T" in flags and not small:
        back = (f'<path d="M76 60 H298 L396 158 V492 H76 Z" fill="{c}" opacity=".45" stroke="{INK}" '
                f'stroke-opacity=".25" stroke-width="6" stroke-linejoin="round"/>')
    page = (f'<path d="{PAGE}" fill="{c}" stroke="{INK}" stroke-opacity=".3" stroke-width="{10 if small else 8}" stroke-linejoin="round"/>'
            f'<path d="{FOLD}" fill="{IVORY}" opacity=".9"/>')
    if not small:
        page += f'<path d="M318 40 L416 138" stroke="{INK}" stroke-opacity=".25" stroke-width="6"/>'
    extra = ""
    if "M" in flags and not small:
        extra += (f'<circle cx="140" cy="84" r="26" fill="{IVORY}"/><text x="140" y="95" font-family="{FONT}" '
                  f'font-weight="bold" font-size="34" fill="{c}" text-anchor="middle">M</text>')
    if "S" in flags and not small:
        extra += f'<path d="M132 70 L168 94 L132 118Z" fill="{IVORY}" stroke="{IVORY}" stroke-width="8" stroke-linejoin="round"/>'
    text = (f'<text x="256" y="{262 if small else (270 if fs > 60 else 262)}" font-family="{FONT}" font-weight="bold" '
            f'font-size="{fs}" fill="{IVORY}" text-anchor="middle">{label}</text>')
    uid = f"{kind}-{ext}{'-s' if small else ''}"
    tile = ti.icon(kind, small=small, uid=uid, standalone=False)
    if small:
        badge = f'<g transform="translate(262 300) scale({210 / 512})">{tile}</g>'
    else:
        badge = (f'<rect x="296" y="342" width="156" height="156" rx="34" fill="#000" opacity=".18"/>'
                 f'<g transform="translate(300 342) scale({150 / 512})">{tile}</g>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{back}{page}{extra}{text}{badge}</svg>'


def render(s, size):
    png = cairosvg.svg2png(bytestring=s.encode(), output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def write_ico(path, kind, ext, flags):
    blobs = []
    for s in ICO_SIZES:
        buf = io.BytesIO()
        render(svg(kind, ext, flags, small=s <= ti.SMALL_MAX), s).save(buf, "PNG")
        blobs.append(buf.getvalue())
    head = struct.pack("<HHH", 0, 1, len(blobs))
    entries, offset = b"", 6 + 16 * len(blobs)
    for s, b in zip(ICO_SIZES, blobs):
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), offset)
        offset += len(b)
    with open(path, "wb") as f:
        f.write(head + entries + b"".join(blobs))


def main(kind, out):
    os.makedirs(out, exist_ok=True)
    for ext, flags in TYPES[kind]:
        with open(os.path.join(out, f"{ext}.svg"), "w") as f:
            f.write(svg(kind, ext, flags) + "\n")
        write_ico(os.path.join(out, f"{ext}.ico"), kind, ext, flags)
        render(svg(kind, ext, flags), 1024).save(os.path.join(out, f"{ext}.icns"))
        print("wrote", ext)


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3) or sys.argv[1] not in TYPES:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2] if len(sys.argv) == 3 else os.path.join(HERE, "..", "assets", "file-icons"))
