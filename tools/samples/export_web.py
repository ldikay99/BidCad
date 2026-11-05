#!/usr/bin/env python3
"""Export the sample drawings for the web app: DXF files plus one small WebP preview each.

The files land in `apps/web/public/samples/` (served as static assets, fetched only when a person opens a
sample from the Start page or from Help > Getting Started). Run it again after changing a generator:

    export BIDCAD_CLI="$HOME/.cache/bidcad/targets/<task>/debug/bidcad-cli"
    python3 -I tools/samples/export_web.py            # build all three and export
    python3 -I tools/samples/export_web.py --from DIR # export from an existing `build_all.py --out DIR`

Needs Pillow (`pip install pillow`) for the previews. Each preview is 320 x 240 and at most 60 KB.
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
DEFAULT_OUT = os.path.join(REPO, "apps", "web", "public", "samples")
NAMES = ["residential-building", "mechanical-assembly", "subdivision-site-plan"]

PREVIEW_SIZE = (320, 240)
PREVIEW_BUDGET = 60 * 1024
# The colour of the drawing area in the dark theme (`--bc-canvas`): the picture is padded with it.
PAD = (27, 32, 39)


def preview(png: str, webp: str) -> int:
    """Fit the model-space PNG into 320 x 240 on the canvas colour and write the smallest WebP under budget."""
    from PIL import Image, ImageChops  # noqa: PLC0415 (only needed here)

    with Image.open(png) as source:
        image = source.convert("RGBA")
    background = Image.new("RGBA", image.size, (0, 0, 0, 255))
    flat = Image.alpha_composite(background, image).convert("RGB")
    # Crop to the drawing (the model-space export keeps a wide empty margin), with a small border.
    differs = ImageChops.difference(flat, Image.new("RGB", flat.size, flat.getpixel((0, 0)))).convert("L")
    box = differs.point(lambda v: 255 if v > 24 else 0).getbbox()
    if box is not None:
        pad = max(flat.width, flat.height) // 50
        flat = flat.crop((max(0, box[0] - pad), max(0, box[1] - pad), min(flat.width, box[2] + pad), min(flat.height, box[3] + pad)))
    flat.thumbnail((PREVIEW_SIZE[0] - 8, PREVIEW_SIZE[1] - 8), Image.Resampling.LANCZOS)
    page = Image.new("RGB", PREVIEW_SIZE, PAD)
    page.paste(flat, ((PREVIEW_SIZE[0] - flat.width) // 2, (PREVIEW_SIZE[1] - flat.height) // 2))
    for quality in range(90, 20, -5):
        page.save(webp, "WEBP", quality=quality, method=6)
        if os.path.getsize(webp) <= PREVIEW_BUDGET:
            break
    return os.path.getsize(webp)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=DEFAULT_OUT, help="folder to write (default apps/web/public/samples)")
    ap.add_argument("--from", dest="source", help="use the output of an earlier build_all.py instead of building")
    ap.add_argument("--cli", help="path to bidcad-cli (or set BIDCAD_CLI)")
    args = ap.parse_args()

    work = args.source or tempfile.mkdtemp(prefix="bidcad-samples-")
    try:
        if args.source is None:
            cmd = [sys.executable, os.path.join(HERE, "build_all.py"), "--out", work]
            if args.cli:
                cmd += ["--cli", args.cli]
            if subprocess.run(cmd).returncode != 0:
                print("build_all.py reported failures; exporting what was written", file=sys.stderr)
        os.makedirs(args.out, exist_ok=True)
        status = 0
        for name in NAMES:
            dxf, png = (os.path.join(work, f"{name}.{ext}") for ext in ("dxf", "png"))
            if not (os.path.exists(dxf) and os.path.exists(png)):
                print(f"missing {name}.dxf or {name}.png in {work}", file=sys.stderr)
                status = 1
                continue
            shutil.copyfile(dxf, os.path.join(args.out, f"{name}.dxf"))
            size = preview(png, os.path.join(args.out, f"{name}.webp"))
            print(f"{name}: dxf {os.path.getsize(dxf):,} bytes, preview {size:,} bytes")
        return status
    finally:
        if args.source is None:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
