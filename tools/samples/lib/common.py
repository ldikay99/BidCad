"""Shared setup for the sample generators: paths, CLI arguments, previews and verification."""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from bidcad import DEFAULT_CLI, Engine  # noqa: E402


def parse_args(name: str) -> argparse.Namespace:
    ap = argparse.ArgumentParser(description=f"Generate {name} with BidCad (bidcad-cli mcp).")
    ap.add_argument("--out", default=os.path.join(HERE, "..", "out"), help="output directory (default tools/samples/out)")
    ap.add_argument("--cli", default=DEFAULT_CLI, help="path to the bidcad-cli binary (or set BIDCAD_CLI)")
    ap.add_argument("--strict", action="store_true", help="stop at the first failing command")
    ap.add_argument("--no-preview", action="store_true", help="skip the PNG/PDF previews")
    return ap.parse_args()


def open_engine(args: argparse.Namespace) -> Engine:
    os.makedirs(args.out, exist_ok=True)
    e = Engine(cli=args.cli, strict=args.strict)
    e.new_drawing(True)
    return e


def pdf_to_png(pdf: str, png_base: str, dpi: int = 60) -> None:
    """Rasterise page 1 of a plotted layout with pdftoppm (poppler), if installed."""
    try:
        subprocess.run(["pdftoppm", "-r", str(dpi), "-png", "-singlefile", pdf, png_base], check=True)
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f"  (no raster of {pdf}: {exc})", file=sys.stderr)


def finish(e: Engine, args: argparse.Namespace, stem: str, layouts: list[str], window: list[list[float]] | None = None) -> None:
    """Save the DXF, a model-space PNG and one PDF/PNG per layout, then report defects."""
    dxf = os.path.join(args.out, f"{stem}.dxf")
    e.x("layout.set", name="Model")
    e.x("zoom", mode="extents")
    e.save(dxf)
    print(f"wrote {dxf}")
    if not args.no_preview:
        png = os.path.join(args.out, f"{stem}.png")
        if window:
            ok, v = e.tool("render", path=png, window=window, width=2400)
            if ok:
                print("  render failed:", v)
        else:
            e.save(png)
        print(f"wrote {png}")
        for lay in layouts:
            slug = lay.split()[0].lower()
            pdf = os.path.join(args.out, f"{stem}-{slug}.pdf")
            e.x("plot", path=pdf, layout=lay)
            pdf_to_png(pdf, os.path.join(args.out, f"{stem}-{slug}"), 70)
    e.report()
    json.dump(e.defects, open(os.path.join(args.out, f"{stem}.defects.json"), "w"), indent=1, ensure_ascii=False, default=str)
