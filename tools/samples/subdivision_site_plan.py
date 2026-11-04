#!/usr/bin/env python3
"""subdivision-site-plan.dxf: a residential development site plan (about 1.9 x 1.7 km), drawn with BidCad.

Plots, blocks and streets, curved avenues made with OFFSET, a river and a lake as splines, contour
lines as splines, trees as blocks (MEASURE and polar/path arrays), parking stalls with ARRAY, hatched
green areas, coordinate ticks at UTM-sized values, and text at several scales. Two paper-space layouts
show the whole site at 1:5000 with a 1:1000 detail, and one block at 1:500.
Units: meters (INSUNITS = 6). Every label, note and layer name is in English.
"""
from __future__ import annotations

import math
import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "lib"))

import common  # noqa: E402
from draft import Draft, polar  # noqa: E402

OX, OY = float(os.environ.get("SITE_OX", 438000.0)), float(os.environ.get("SITE_OY", 4581000.0))  # UTM-like origin: large coordinates stress precision and zoom
ORIGIN = (OX, OY)

# development grid (local metres)
VX = [140, 420, 700, 980, 1260]       # vertical street centre lines
HY = [140, 380, 620, 860]             # horizontal street centre lines
HALF = 7                              # half street width (14 m between block edges)
BOUNDARY = (60, 60, 1340, 940)


def W(x: float, y: float):
    return (OX + x, OY + y)


LAYERS = [
    ("C-PROP-BNDY", 7, "DASHDOT", 0.50),
    ("C-BLOCK", 7, None, 0.35),
    ("C-SIDEWALK", 8, None, 0.13),
    ("C-LOT", 9, None, 0.18),
    ("C-LOT-TEXT", 7, None, 0.13),
    ("C-BLDG", 9, None, 0.13),
    ("C-ROAD-CNTR", 2, "CENTER", 0.13),
    ("C-ROAD-EDGE", 7, None, 0.35),
    ("C-ROAD-TEXT", 6, None, 0.13),
    ("C-TREE", 82, None, 0.13),
    ("C-GREEN", 82, None, 0.09),
    ("C-PARKING", 5, None, 0.18),
    ("C-CIVIC", 30, None, 0.25),
    ("C-COMMERCIAL", 1, None, 0.25),
    ("C-WATER", 4, None, 0.35),
    ("C-CONTOUR", 8, None, 0.09),
    ("C-CONTOUR-MAJOR", 9, None, 0.25),
    ("C-TOPO-TEXT", 9, None, 0.09),
    ("C-COORD", 8, None, 0.13),
    ("C-ANNO", 7, None, 0.25),
    ("C-ANNO-DIMS", 3, None, 0.13),
    ("C-LEGEND", 7, None, 0.18),
    ("C-LIGHT", 2, None, 0.13),
    ("G-ANNO-TTLB", 7, None, 0.35),
    ("G-ANNO-NPLT", 8, None, 0.09),
]


def setup(d: Draft) -> None:
    e = d.e
    e.x("units", lunits=2, luprec=2, insunits=6)
    e.x("style", name="SITE", font="LiberationSans-Regular.ttf", current=True)
    e.x("style", name="SITE-B", font="LiberationSans-Bold.ttf")
    e.x("linetype", names=["CENTER", "DASHDOT", "HIDDEN", "PHANTOM"])
    e.x("ltscale", scale=6)
    e.x("layer.apply", create=[dict(name=n, color=c, lineweight=lw, **({"linetype": lt} if lt else {})) for n, c, lt, lw in LAYERS],
        current="C-BLOCK")
    d.layer = "C-BLOCK"
    e.x("layer.set", name="G-ANNO-NPLT", plot=False)
    e.x("dimstyle", name="SITE-1000", current=True, DIMSCALE=1, DIMTSZ=1.5, DIMDEC=2, DIMEXO=1.0, DIMEXE=1.0, DIMTAD=1, DIMGAP=1.0,
        DIMTXSTY="SITE", DIMTXT=2.5, DIMDLE=1.0, DIMLUNIT=2, DIMZIN=8, DIMDSEP=".")


def define_blocks(d: Draft) -> None:
    def tree(r: float, spokes: int):
        def build():
            d.circle((0, 0), r)
            d.circle((0, 0), r * 0.18)
            for k in range(spokes):
                a = math.radians(360 * k / spokes + 15)
                d.line((r * 0.18 * math.cos(a), r * 0.18 * math.sin(a)), (r * 0.8 * math.cos(a), r * 0.8 * math.sin(a)))
        return build
    d.define_block("TREE", (0, 0), tree(4.0, 8), "Street tree, crown 8 m")
    d.define_block("TREE-LARGE", (0, 0), tree(7.0, 12), "Park tree, crown 14 m")

    def lamp():
        d.circle((0, 0), 0.9)
        d.line((-1.6, 0), (1.6, 0))
        d.line((0, -1.6), (0, 1.6))
    d.define_block("STREET-LAMP", (0, 0), lamp, "Street lamp")

    def spot():
        d.line((-1.5, 0), (1.5, 0))
        d.line((0, -1.5), (0, 1.5))
        d.attdef("ELEV", (2.0, 0.5), 2.2, default="100.00")
    d.define_block("SPOT-ELEV", (0, 0), spot, "Spot elevation")

    def stall():
        d.rect((0, 0), (2.5, 5.0))
        d.line((0.2, 0.3), (2.3, 0.3))
    d.define_block("PARKING-STALL", (0, 0), stall, "Parking stall 2.5 x 5 m")

    def title_block(name: str, w: int, h: int, strip: int):
        def build():
            right, top = w - 10, 10 + strip
            d.rect((20, 10), (right, h - 10))
            d.line((20, top), (right, top))
            fw = 60
            c0 = right - 3 * fw
            mid = 10 + strip / 2
            d.line((c0, 10), (c0, top))
            d.line((c0, mid), (right, mid))
            for k in (1, 2):
                d.line((c0 + fw * k, 10), (c0 + fw * k, top))
            for k, (tag, lab) in enumerate((("SCALE", "SCALE"), ("DATE", "DATE"), ("SHEET", "SHEET"))):
                xx = c0 + fw * k + 2
                d.text((xx, top - 5), lab, 1.8)
                d.attdef(tag, (xx, top - 13), 3.5, default=lab)
            for k, (tag, lab) in enumerate((("DRAWN_BY", "DRAWN BY"), ("CHECKED_BY", "CHECKED BY"), ("COORD_SYS", "COORDINATE SYSTEM"))):
                xx = c0 + fw * k + 2
                d.text((xx, mid - 5), lab, 1.8)
                d.attdef(tag, (xx, mid - 13), 3.0, default=lab[:10])
            tx = c0 - 230
            d.line((tx, 10), (tx, top))
            d.text((tx + 3, top - 5), "DRAWING TITLE", 1.8)
            d.attdef("TITLE", (tx + 3, top - 16), 6.0, default="TITLE")
            d.line((tx, mid), (c0, mid))
            d.text((tx + 3, mid - 5), "DEVELOPER", 1.8)
            d.attdef("DEVELOPER", (tx + 3, mid - 13), 3.5, default="DEVELOPER")
            d.text((tx + 3 + 110, mid - 5), "UNITS", 1.8)
            d.attdef("UNITS", (tx + 3 + 110, mid - 13), 3.5, default="meters")
            ox = 20 + strip
            d.line((ox, 10), (ox, top))
            d.text((ox + 4, top - 5), "SITE PLANNING", 1.8)
            d.text((ox + 4, top - 12), "SAMPLE PLANNING STUDIO", 3.5, style="SITE-B")
            d.text((ox + 4, top - 20), "5 Sample Avenue, Anytown", 2.2)
            d.text((ox + 4, top - 36), "Project: ACACIA GROVE SUBDIVISION", 2.2)
            # emblem: three plots in a block
            s = strip
            d.rect((20, 10), (20 + s, top))
            for k in range(3):
                d.rect((20 + s * 0.15 + k * s * 0.24, 10 + s * 0.2), (20 + s * 0.15 + k * s * 0.24 + s * 0.2, 10 + s * 0.8))
        d.define_block(name, (0, 0), build, f"Original title block for a {w} x {h} mm sheet")

    title_block("TITLEBLOCK-SITE-A1", 841, 594, 55)


# ---------------------------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------------------------
def spline_xy(pts, closed=False):
    return [W(x, y) for x, y in pts], closed


def hill(cx, cy, r0, phi):
    """A closed, slightly irregular contour around (cx, cy)."""
    pts = []
    for k in range(24):
        t = 2 * math.pi * k / 24
        r = r0 * (1 + 0.12 * math.sin(2 * t + phi) + 0.07 * math.sin(3 * t + 2 * phi))
        pts.append((cx + r * math.cos(t), cy + r * math.sin(t)))
    return pts


def river_points():
    return [(-150, -60), (150, -140), (420, -90), (700, -170), (980, -110), (1250, -190), (1520, -120), (1800, -200)]


def offset_curve(pts, dist):
    """Parallel polyline at `dist` (positive = left of the direction of travel), by vertex normals."""
    out = []
    for i, (x, y) in enumerate(pts):
        a = pts[max(i - 1, 0)]
        b = pts[min(i + 1, len(pts) - 1)]
        tx, ty = b[0] - a[0], b[1] - a[1]
        n = math.hypot(tx, ty) or 1.0
        out.append((x - ty / n * dist, y + tx / n * dist))
    return out


def catmull(pts, per=8):
    """Densify a point list with a Catmull-Rom curve (used where closed boundaries need explicit points)."""
    out = []
    n = len(pts)
    for i in range(n - 1):
        p0, p1, p2, p3 = pts[max(i - 1, 0)], pts[i], pts[i + 1], pts[min(i + 2, n - 1)]
        for k in range(per):
            t = k / per
            out.append(tuple(0.5 * ((2 * p1[j]) + (-p0[j] + p2[j]) * t + (2 * p0[j] - 5 * p1[j] + 4 * p2[j] - p3[j]) * t * t
                                    + (-p0[j] + 3 * p1[j] - 3 * p2[j] + p3[j]) * t ** 3) for j in (0, 1)))
    out.append(pts[-1])
    return out


# ---------------------------------------------------------------------------------------------
# Drawing
# ---------------------------------------------------------------------------------------------
def draw_terrain(d: Draft) -> None:
    rng = random.Random(7)
    hills = [((260, 1180), 1.0, 1.0), ((1160, 1230), 2.1, 1.0), ((-190, 420), 3.3, 0.62)]
    for (cx, cy), phi, sc in hills:
        for k, r0 in enumerate(int(v * sc) for v in range(40, 300, 40)):
            elev = 100 + 5 * k
            pts = hill(cx, cy, r0, phi + 0.15 * k)
            master = k % 5 == 4
            d.spline([W(*p) for p in pts], closed=True, layer="C-CONTOUR-MAJOR" if master else "C-CONTOUR")
            # label at 45 degrees on the contour
            lp = pts[3]
            d.text(W(*lp), f"{elev}", 6, "MC", rot=-30, layer="C-TOPO-TEXT")
        d.insert("SPOT-ELEV", W(cx, cy), layer="C-TOPO-TEXT", ELEV="130.00")


def draw_hydrography(d: Draft) -> None:
    rp = river_points()
    d.on("C-WATER")
    center = d.spline([W(*p) for p in rp], layer="C-WATER")
    north = offset_curve(rp, 22)
    south = offset_curve(rp, -22)
    # water: banks as splines, closed by short end caps, then hatched through a closed polyline outline
    poly = catmull(north, 6) + list(reversed(catmull(south, 6)))
    h = d.handle(d.pline([W(*p) for p in poly], closed=True, layer="C-WATER"))
    if h:
        d.hatch(handles=[h], pattern="ZIGZAG", scale=3, layer="C-GREEN")
    # lake east of the development
    lake = [(1440 + 70 * math.cos(t) * (1 + 0.2 * math.sin(3 * t)), 520 + 105 * math.sin(t) * (1 + 0.15 * math.cos(2 * t)))
            for t in [2 * math.pi * k / 20 for k in range(20)]]
    lh = d.handle(d.spline([W(*p) for p in lake], closed=True, layer="C-WATER"))
    if lh:
        d.hatch(handles=[lh], pattern="ZIGZAG", scale=3, layer="C-GREEN")
    d.text(W(1440, 520), "WILLOW LAKE", 14, "MC", rot=90, layer="C-ANNO", style="SITE-B")
    d.text(W(1000, -150), "CLEAR RIVER", 22, "MC", rot=-4, layer="C-ANNO", style="SITE-B")


def draw_curved_roads(d: Draft) -> dict:
    """Roads with arcs (polyline bulges) whose edges are made by OFFSET; returns handles for the array commands."""
    out = {}
    # West Perimeter Avenue: a gentle arc along the west side of the development
    d.on("C-ROAD-CNTR")
    av = d.handle(d.pline([{"p": W(30, 80), "bulge": 0.18}, W(30, 940)], layer="C-ROAD-CNTR"))
    out["avenue"] = av
    if av:
        for dist in (6, 9.5):
            for side in (-1, 1):
                d.on("C-ROAD-EDGE" if dist == 6 else "C-SIDEWALK")
                d.x("offset", handle=av, distance=dist, side=list(W(30 + side * 100, 500)), layer="current")
    d.on("C-ROAD-TEXT")
    d.text(W(-8, 500), "WEST PERIMETER AVENUE", 9, "MC", rot=90, layer="C-ROAD-TEXT")
    # South Perimeter Road with a roundabout where the access road arrives
    d.on("C-ROAD-CNTR")
    ps = d.handle(d.line(W(-100, 40), W(1500, 40)))
    if ps:
        for dist in (7,):
            for side in (-1, 1):
                d.on("C-ROAD-EDGE")
                d.x("offset", handle=ps, distance=dist, side=list(W(700, 40 + side * 20)), layer="current")
    d.on("C-ROAD-EDGE")
    d.circle(W(700, 40), 24)
    d.circle(W(700, 40), 9)
    d.on("C-GREEN")
    ih = d.handle(d.circle(W(700, 40), 9))
    if ih:
        d.hatch(handles=[ih], pattern="GRASS", scale=1.2)
    d.on("C-ROAD-CNTR")
    d.line(W(700, -180), W(700, 15))
    d.on("C-ROAD-EDGE")
    for sx in (-7, 7):
        d.line(W(700 + sx, -180), W(700 + sx, 16))
    d.text(W(715, -80), "MAIN ENTRANCE ROAD", 8, "ML", rot=90, layer="C-ROAD-TEXT")
    d.text(W(260, 52), "SOUTH PERIMETER ROAD", 8, "MC", layer="C-ROAD-TEXT")
    # lamp posts along the avenue with a path array
    d.on("C-LIGHT")
    lamp = d.handle(d.insert("STREET-LAMP", W(18, 80), layer="C-LIGHT"))
    if lamp and av:
        d.x("arraypath", handles=[lamp], path=av, count=24, align=False)
    out["roundabout"] = W(700, 40)
    return out


def draw_grid(d: Draft) -> dict:
    """Streets (as the gaps between blocks), blocks with their sidewalk line, centre lines, names."""
    blocks = {}
    d.on("C-ROAD-CNTR")
    for x in VX:
        d.line(W(x, 40), W(x, 940))
    for y in HY:
        d.line(W(60, y), W(1340, y))
    for c in range(4):
        for r in range(3):
            x0, x1 = VX[c] + HALF, VX[c + 1] - HALF
            y0, y1 = HY[r] + HALF, HY[r + 1] - HALF
            d.on("C-BLOCK")
            h = d.handle(d.rect(W(x0, y0), W(x1, y1), fillet=14))
            d.on("C-SIDEWALK")
            d.rect(W(x0 + 3, y0 + 3), W(x1 - 3, y1 - 3), fillet=11)
            blocks[(c, r)] = (x0, y0, x1, y1, h)
    # street names
    d.on("C-ROAD-TEXT")
    for i, x in enumerate(VX):
        for r in range(3):
            d.text(W(x, (HY[r] + HY[r + 1]) / 2), f"STREET {i + 1}", 8, "MC", rot=90, layer="C-ROAD-TEXT")
    for j, y in enumerate(HY):
        for c in range(4):
            d.text(W((VX[c] + VX[c + 1]) / 2, y), f"AVENUE {'ABCD'[j]}", 8, "MC", layer="C-ROAD-TEXT")
    return blocks


def draw_plots(d: Draft, blocks) -> None:
    rng = random.Random(2026)
    n = 0
    skip = {(1, 1): "park", (2, 2): "shops", (0, 2): "school"}
    for (c, r), (x0, y0, x1, y1, bh) in blocks.items():
        if (c, r) in skip:
            continue
        ix0, iy0, ix1, iy1 = x0 + 6, y0 + 6, x1 - 6, y1 - 6
        rows, cols = 4, 8
        rh = (iy1 - iy0) / rows
        # column widths with a small seeded jitter
        w = [1 + rng.uniform(-0.18, 0.18) for _ in range(cols)]
        s = sum(w)
        xs = [ix0]
        for k in range(cols):
            xs.append(xs[-1] + (ix1 - ix0) * w[k] / s)
        for ri in range(rows):
            ya, yb = iy0 + ri * rh, iy0 + (ri + 1) * rh
            for ci in range(cols):
                xa, xb = xs[ci], xs[ci + 1]
                n += 1
                d.on("C-LOT")
                d.rect(W(xa, ya), W(xb, yb))
                area = (xb - xa) * (yb - ya)
                d.on("C-LOT-TEXT")
                cx, cy = (xa + xb) / 2, (ya + yb) / 2
                d.text(W(cx, cy + 3), f"L-{n:03d}", 3.2, "MC", layer="C-LOT-TEXT")
                d.text(W(cx, cy - 2), f"{area:,.0f} m²", 2.2, "MC", layer="C-LOT-TEXT")
                # house footprint
                hw, hd = min(14, (xb - xa) * 0.5), min(11, (yb - ya) * 0.35)
                d.rect(W(cx - hw / 2, cy - hd / 2 - 12), W(cx + hw / 2, cy + hd / 2 - 12), layer="C-BLDG")
    print(f"  residential plots: {n}")


def draw_special_blocks(d: Draft, blocks) -> None:
    # --- central park (block 1,1): grass, a pond, paths, a fountain with a polar array of trees
    x0, y0, x1, y1, _ = blocks[(1, 1)]
    d.on("C-GREEN")
    ph = d.handle(d.rect(W(x0 + 6, y0 + 6), W(x1 - 6, y1 - 6), fillet=10, layer="C-GREEN"))
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    pond = [(cx - 60 + 50 * math.cos(t) * (1 + 0.15 * math.sin(2 * t)), cy - 20 + 30 * math.sin(t) * (1 + 0.2 * math.cos(3 * t)))
            for t in [2 * math.pi * k / 16 for k in range(16)]]
    pdh = d.handle(d.spline([W(*p) for p in pond], closed=True, layer="C-WATER"))
    d.on("C-GREEN")
    if ph and pdh:
        d.hatch(handles=[ph, pdh], pattern="GRASS", scale=1.6)
    if pdh:
        d.hatch(handles=[pdh], pattern="ZIGZAG", scale=1.5, layer="C-WATER")
    # paths: two crossing diagonals and a ring around the fountain
    d.on("C-SIDEWALK")
    d.line(W(x0 + 10, y0 + 10), W(x1 - 10, y1 - 10))
    d.line(W(x0 + 10, y1 - 10), W(x1 - 10, y0 + 10))
    d.circle(W(cx + 45, cy + 40), 30)
    d.circle(W(cx + 45, cy + 40), 6)
    # trees on a ring (polar array of one tree)
    t = d.handle(d.insert("TREE-LARGE", W(cx + 45 + 18, cy + 40), layer="C-TREE"))
    if t:
        d.x("arraypolar", handles=[t], center=list(W(cx + 45, cy + 40)), count=10, rotate=False)
    for k in range(40):
        d.insert("TREE-LARGE", W(rng_f(k, 1, x0 + 20, x1 - 20), rng_f(k, 2, y0 + 20, y1 - 20)), layer="C-TREE")
    d.on("C-ANNO")
    d.text(W(cx - 60, cy - 70), "CENTRAL PARK", 12, "MC", layer="C-ANNO", style="SITE-B")
    d.text(W(cx - 60, cy - 84), "area 4.6 ha", 5, "MC", layer="C-ANNO")

    # --- shopping block (block 2,2): building, parking arrays on three sides
    x0, y0, x1, y1, _ = blocks[(2, 2)]
    d.on("C-COMMERCIAL")
    bh = d.handle(d.rect(W(x0 + 70, y0 + 70), W(x1 - 70, y1 - 70), layer="C-COMMERCIAL"))
    if bh:
        d.hatch(handles=[bh], pattern="ANSI31", scale=3, layer="C-COMMERCIAL")
    d.text(W((x0 + x1) / 2, (y0 + y1) / 2), "SHOPPING CENTER", 12, "MC", layer="C-ANNO", style="SITE-B")
    d.text(W((x0 + x1) / 2, (y0 + y1) / 2 - 14), "commercial use · 3.1 ha", 5, "MC", layer="C-ANNO")
    st = d.handle(d.insert("PARKING-STALL", W(x0 + 10, y0 + 12), layer="C-PARKING"))
    if st:
        d.x("arrayrect", handles=[st], rows=2, cols=22, rowSpacing=5.0, colSpacing=2.5, associative=False)
    st2 = d.handle(d.insert("PARKING-STALL", W(x0 + 10, y1 - 22), layer="C-PARKING"))
    if st2:
        d.x("arrayrect", handles=[st2], rows=2, cols=22, rowSpacing=5.0, colSpacing=2.5, associative=False)
    st3 = d.handle(d.insert("PARKING-STALL", W(x0 + 12, y0 + 25), rot=90, layer="C-PARKING"))
    if st3:
        d.x("arrayrect", handles=[st3], rows=18, cols=1, rowSpacing=2.5, colSpacing=5.0, axisAngle=0)
    d.on("C-PARKING")
    d.text(W(x0 + 40, y0 + 5), "PARKING 88 STALLS", 4, "ML", layer="C-ANNO")

    # --- school (block 0,2): building, court with lines, grass
    x0, y0, x1, y1, _ = blocks[(0, 2)]
    d.on("C-CIVIC")
    d.rect(W(x0 + 30, y0 + 20), W(x0 + 120, y0 + 60), layer="C-CIVIC")
    d.rect(W(x0 + 60, y0 + 100), W(x0 + 200, y0 + 180), layer="C-CIVIC")
    d.line(W(x0 + 130, y0 + 100), W(x0 + 130, y0 + 180))
    d.circle(W(x0 + 130, y0 + 140), 12)
    d.text(W(x0 + 75, y0 + 40), "SCHOOL", 8, "MC", layer="C-ANNO", style="SITE-B")
    d.text(W(x0 + 130, y0 + 190), "SPORTS COURT", 5, "MC", layer="C-ANNO")
    gh = d.handle(d.rect(W(x0 + 8, y0 + 8), W(x1 - 8, y1 - 8), fillet=8, layer="C-GREEN"))
    if gh:
        d.hatch(handles=[gh], pattern="GRASS", scale=1.0, layer="C-GREEN")


def rng_f(k, salt, lo, hi):
    return lo + ((math.sin(k * 12.9898 + salt * 78.233) * 43758.5453) % 1.0) * (hi - lo)


def draw_street_trees(d: Draft, blocks) -> None:
    """Trees every 18 m around each block, placed with MEASURE on the sidewalk outline."""
    d.on("C-TREE")
    for (c, r), (x0, y0, x1, y1, bh) in blocks.items():
        h = d.handle(d.rect(W(x0 - 3.5, y0 - 3.5), W(x1 + 3.5, y1 + 3.5), fillet=17, layer="C-TREE"))
        if h:
            d.x("measure", handle=h, length=18, block="TREE")
            d.x("erase", handles=[h])


def draw_boundary_and_coords(d: Draft) -> None:
    bx0, by0, bx1, by1 = BOUNDARY
    d.on("C-PROP-BNDY")
    d.rect(W(bx0, by0), W(bx1, by1))
    d.text(W((bx0 + bx1) / 2, by1 + 14), "SITE BOUNDARY · 112.6 ha", 14, "MC", layer="C-ANNO", style="SITE-B")
    # coordinate crosses every 200 m and labels on the margins
    d.on("C-COORD")
    for gx in range(-200, 1801, 200):
        for gy in range(-200, 1601, 200):
            d.line(W(gx - 12, gy), W(gx + 12, gy))
            d.line(W(gx, gy - 12), W(gx, gy + 12))
    for gx in range(-200, 1801, 200):
        d.text(W(gx, -260), f"E {OX + gx:,.0f}", 12, "MC", layer="C-COORD")
        d.text(W(gx, 1660), f"E {OX + gx:,.0f}", 12, "MC", layer="C-COORD")
    for gy in range(-200, 1601, 200):
        d.text(W(-250, gy), f"N {OY + gy:,.0f}", 12, "MC", rot=90, layer="C-COORD")
        d.text(W(1850, gy), f"N {OY + gy:,.0f}", 12, "MC", rot=90, layer="C-COORD")


def draw_annotations(d: Draft) -> None:
    d.on("C-ANNO")
    d.text(W(800, 1580), "ACACIA GROVE SUBDIVISION", 60, "MC", layer="C-ANNO", style="SITE-B")
    d.text(W(800, 1500), "MASTER SITE PLAN", 28, "MC", layer="C-ANNO")
    d.text(W(800, 1448), "Projected coordinate system, UTM zone 30N · units in meters", 9, "MC", layer="C-ANNO")
    # north arrow
    c = W(1600, 1380)
    d.circle(c, 70, layer="C-ANNO")
    d.solid([(c[0], c[1] + 120), (c[0] - 32, c[1] - 56), (c[0], c[1] - 24)], layer="C-ANNO")
    d.pline([(c[0], c[1] - 24), (c[0] + 32, c[1] - 56), (c[0], c[1] + 120)], layer="C-ANNO")
    d.text((c[0], c[1] + 148), "N", 36, "MC", layer="C-ANNO", style="SITE-B")
    # graphic scale bar: 0-100-200-500 m at the south margin
    sx, sy = W(1450, 1280)
    d.on("C-ANNO")
    for k, (a, b) in enumerate(((0, 100), (100, 200), (200, 500))):
        r = d.handle(d.rect((sx + a, sy), (sx + b, sy + 12)))
        if k % 2 == 0 and r:
            d.hatch(handles=[r], pattern="SOLID")
    for m in (0, 100, 200, 500):
        d.text((sx + m, sy - 18), str(m), 9, "MC")
    d.text((sx + 250, sy + 28), "GRAPHIC SCALE (m)", 10, "MC")
    # notes at a small scale
    d.mtext(W(1500, 1240), "NOTES\\P1. Contour interval 5 m; major contours every 25 m.\\P2. Lots are numbered consecutively.\\P"
            "3. Areas are measured on plan.\\P4. Existing vegetation outside the site boundary is to be retained.", 6, width=330, layer="C-ANNO")
    # frontage dimensions on one block, drawn with a 1:1000 dimension style
    d.on("C-ANNO-DIMS")
    x0, y0, x1, y1 = 147, 147, 413, 373
    d.dim(W(x0, y0), W(x1, y0), W((x0 + x1) / 2, y0 - 20))
    d.dim(W(x0, y0), W(x0, y1), W(x0 - 20, (y0 + y1) / 2))
    d.dim(W(x1, y0 + 6), W(x1, y1 - 6), W(x1 + 17, (y0 + y1) / 2))
    # legend swatches and table
    lx, ly = W(1560, 1100)
    d.on("C-LEGEND")
    items = [("Residential lot", "C-LOT", None), ("Green space", "C-GREEN", "GRASS"), ("Water", "C-WATER", "ZIGZAG"),
             ("Public facility", "C-CIVIC", None), ("Commercial", "C-COMMERCIAL", "ANSI31"), ("Parking", "C-PARKING", None)]
    d.text((lx, ly + 40), "LEGEND", 22, "ML", layer="C-LEGEND", style="SITE-B")
    for k, (txt, lay, pat) in enumerate(items):
        y = ly - k * 30
        r = d.handle(d.rect((lx, y - 18), (lx + 36, y + 2), layer=lay))
        if pat and r:
            d.hatch(handles=[r], pattern=pat, scale=2, layer=lay)
        d.text((lx + 50, y - 8), txt, 12, "ML", layer="C-LEGEND")
    d.x("tablestyle", name="SITE PLANNING", textHeight=11, current=True)
    for cs in ("Title", "Header", "Data"):
        d.x("tablestyle.cellstyle", name=cs, textStyle="SITE", align="MC")
    data = [["Residential", "62.4", "55.4"], ["Public facility", "4.8", "4.3"], ["Commercial", "3.1", "2.8"],
            ["Green space", "12.6", "11.2"], ["Roads", "29.7", "26.3"]]
    # one width per column; the title row is merged across the table by default
    d.x("table", at=list(W(1560, 880)), rows=len(data), rowHeight=24, colWidth=[130, 70, 70], title="LAND USE SCHEDULE",
        header=["USE", "AREA (ha)", "%"], cells=data)


# ---------------------------------------------------------------------------------------------
# Layouts
# ---------------------------------------------------------------------------------------------
def viewport(d: Draft, layout: str, p1, p2, center, scale: str):
    d.on("G-ANNO-NPLT")
    res = d.x("mview", p1=list(p1), p2=list(p2), layout=layout)
    vh = res["viewports"][0] if res else None
    if vh:
        d.x("viewport.set", handle=vh, scale=scale, center=list(center), locked=True)


def new_layout(d: Draft, name: str, attribs: dict) -> None:
    d.e.x("layout.new", name=name, viewport=False)
    d.e.x("layout.set", name=name)
    d.e.x("pagesetup", layout=name, paper="A1", landscape=True, margins=[0, 0, 0, 0], plotStyleTable="monochrome.ctb")
    d.insert("TITLEBLOCK-SITE-A1", (0, 0), layer="G-ANNO-TTLB", **attribs)


def build_layouts(d: Draft) -> list[str]:
    n1 = "A1-01 MASTER PLAN"
    new_layout(d, n1, dict(TITLE="MASTER PLAN 1:5000", DEVELOPER="Acacia Grove Development Co.", UNITS="meters", SCALE="1:5000 / 1:1000",
                           DATE="2026-11-04", SHEET="U-01 / 02", DRAWN_BY="A. Sample", CHECKED_BY="B. Reviewer", COORD_SYS="UTM 30N"))
    viewport(d, n1, (25, 75), (450, 584), (OX + 800, OY + 600), "1:5000")  # converted from metres to the millimetre sheet
    viewport(d, n1, (455, 75), (835, 584), (OX + 560, OY + 500), "1:1000")
    d.on("C-ANNO")
    d.text((25, 70), "MASTER PLAN  1:5000", 4, "L", layer="C-ANNO", style="SITE-B")
    d.text((455, 70), "CENTRAL PARK DETAIL  1:1000", 4, "L", layer="C-ANNO", style="SITE-B")
    n2 = "A1-02 BLOCK DETAIL"
    new_layout(d, n2, dict(TITLE="BLOCK DETAIL 1:500", DEVELOPER="Acacia Grove Development Co.", UNITS="meters", SCALE="1:500",
                           DATE="2026-11-04", SHEET="U-02 / 02", DRAWN_BY="A. Sample", CHECKED_BY="B. Reviewer", COORD_SYS="UTM 30N"))
    viewport(d, n2, (25, 75), (835, 584), (OX + 280, OY + 260), "1:500")
    return [n1, n2]


def main() -> int:
    args = common.parse_args("subdivision-site-plan")
    e = common.open_engine(args)
    d = Draft(e)
    setup(d)
    define_blocks(d)
    draw_terrain(d)
    draw_hydrography(d)
    blocks = draw_grid(d)
    draw_plots(d, blocks)
    draw_special_blocks(d, blocks)
    draw_street_trees(d, blocks)
    draw_curved_roads(d)
    draw_boundary_and_coords(d)
    draw_annotations(d)
    layouts = build_layouts(d)
    common.finish(e, args, "subdivision-site-plan", layouts)
    e.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
