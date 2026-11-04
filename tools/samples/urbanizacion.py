#!/usr/bin/env python3
"""urbanizacion.dxf: a residential development site plan (about 1.9 x 1.7 km), drawn with BidCad.

Plots, blocks and streets, curved avenues made with OFFSET, a river and a lake as splines, contour
lines as splines, trees as blocks (MEASURE and polar/path arrays), parking stalls with ARRAY, hatched
green areas, coordinate ticks at UTM-sized values, and text at several scales. Two paper-space layouts
show the whole site at 1:5000 with a 1:1000 detail, and one block at 1:500.
Units: metres (INSUNITS = 6). Labels are in Spanish; code and comments are in English.
"""
from __future__ import annotations

import math
import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "lib"))

import common  # noqa: E402
from draft import Draft, polar  # noqa: E402

OX, OY = float(os.environ.get("URB_OX", 438000.0)), float(os.environ.get("URB_OY", 4581000.0))  # UTM-like origin: large coordinates stress precision and zoom
ORIGIN = (OX, OY)

# development grid (local metres)
VX = [140, 420, 700, 980, 1260]       # vertical street centre lines
HY = [140, 380, 620, 860]             # horizontal street centre lines
HALF = 7                              # half street width (14 m between block edges)
BOUNDARY = (60, 60, 1340, 940)


def W(x: float, y: float):
    return (OX + x, OY + y)


LAYERS = [
    ("URB-LIMITE", 7, "DASHDOT", 0.50),
    ("URB-MANZANAS", 7, None, 0.35),
    ("URB-ACERAS", 8, None, 0.13),
    ("URB-LOTES", 9, None, 0.18),
    ("URB-LOTES-TXT", 7, None, 0.13),
    ("URB-EDIFICIOS", 9, None, 0.13),
    ("URB-EJES-VIA", 2, "CENTER", 0.13),
    ("URB-VIAL-BORDE", 7, None, 0.35),
    ("URB-VIAL-TXT", 6, None, 0.13),
    ("URB-ARBOLES", 82, None, 0.13),
    ("URB-VERDE", 82, None, 0.09),
    ("URB-APARCAMIENTO", 5, None, 0.18),
    ("URB-EQUIPAMIENTO", 30, None, 0.25),
    ("URB-COMERCIAL", 1, None, 0.25),
    ("URB-HIDROGRAFIA", 4, None, 0.35),
    ("URB-CURVAS", 8, None, 0.09),
    ("URB-CURVAS-MAESTRAS", 9, None, 0.25),
    ("URB-CURVAS-TXT", 9, None, 0.09),
    ("URB-COORDENADAS", 8, None, 0.13),
    ("URB-ROTULOS", 7, None, 0.25),
    ("URB-COTAS", 3, None, 0.13),
    ("URB-LEYENDA", 7, None, 0.18),
    ("URB-ALUMBRADO", 2, None, 0.13),
    ("RTL-MARCO", 7, None, 0.35),
    ("RTL-VIEWPORTS", 8, None, 0.09),
]


def setup(d: Draft) -> None:
    e = d.e
    e.x("units", lunits=2, luprec=2, insunits=6)
    e.x("style", name="URB", font="LiberationSans-Regular.ttf", current=True)
    e.x("style", name="URB-B", font="LiberationSans-Bold.ttf")
    e.x("linetype", names=["CENTER", "DASHDOT", "HIDDEN", "PHANTOM"])
    e.x("ltscale", scale=6)
    e.x("layer.apply", create=[dict(name=n, color=c, lineweight=lw, **({"linetype": lt} if lt else {})) for n, c, lt, lw in LAYERS],
        current="URB-MANZANAS")
    d.layer = "URB-MANZANAS"
    e.x("layer.set", name="RTL-VIEWPORTS", plot=False)
    e.x("dimstyle", name="URB1000", current=True, DIMSCALE=1, DIMTSZ=1.5, DIMDEC=2, DIMEXO=1.0, DIMEXE=1.0, DIMTAD=1, DIMGAP=1.0,
        DIMTXSTY="URB", DIMTXT=2.5, DIMDLE=1.0, DIMLUNIT=2, DIMZIN=8, DIMDSEP=",")


def define_blocks(d: Draft) -> None:
    def tree(r: float, spokes: int):
        def build():
            d.circle((0, 0), r)
            d.circle((0, 0), r * 0.18)
            for k in range(spokes):
                a = math.radians(360 * k / spokes + 15)
                d.line((r * 0.18 * math.cos(a), r * 0.18 * math.sin(a)), (r * 0.8 * math.cos(a), r * 0.8 * math.sin(a)))
        return build
    d.define_block("ARBOL", (0, 0), tree(4.0, 8), "Street tree, crown 8 m")
    d.define_block("ARBOL-GRANDE", (0, 0), tree(7.0, 12), "Park tree, crown 14 m")

    def lamp():
        d.circle((0, 0), 0.9)
        d.line((-1.6, 0), (1.6, 0))
        d.line((0, -1.6), (0, 1.6))
    d.define_block("FAROLA", (0, 0), lamp, "Street lamp")

    def spot():
        d.line((-1.5, 0), (1.5, 0))
        d.line((0, -1.5), (0, 1.5))
        d.attdef("COTA", (2.0, 0.5), 2.2, default="100,00")
    d.define_block("COTA-PUNTO", (0, 0), spot, "Spot elevation")

    def stall():
        d.rect((0, 0), (2.5, 5.0))
        d.line((0.2, 0.3), (2.3, 0.3))
    d.define_block("PLAZA-APARCA", (0, 0), stall, "Parking stall 2,5 x 5 m")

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
            for k, (tag, lab) in enumerate((("ESCALA", "ESCALA"), ("FECHA", "FECHA"), ("HOJA", "HOJA"))):
                xx = c0 + fw * k + 2
                d.text((xx, top - 5), lab, 1.8)
                d.attdef(tag, (xx, top - 13), 3.5, default=lab)
            for k, (tag, lab) in enumerate((("DIBUJADO", "DIBUJADO"), ("REVISADO", "REVISADO"), ("SISTEMA", "SISTEMA DE COORDENADAS"))):
                xx = c0 + fw * k + 2
                d.text((xx, mid - 5), lab, 1.8)
                d.attdef(tag, (xx, mid - 13), 3.0, default=lab[:10])
            tx = c0 - 230
            d.line((tx, 10), (tx, top))
            d.text((tx + 3, top - 5), "PLANO", 1.8)
            d.attdef("TITULO", (tx + 3, top - 16), 6.0, default="TITULO")
            d.line((tx, mid), (c0, mid))
            d.text((tx + 3, mid - 5), "PROMOTOR", 1.8)
            d.attdef("PROMOTOR", (tx + 3, mid - 13), 3.5, default="PROMOTOR")
            d.text((tx + 3 + 110, mid - 5), "UNIDADES", 1.8)
            d.attdef("UNIDADES", (tx + 3 + 110, mid - 13), 3.5, default="metros")
            ox = 20 + strip
            d.line((ox, 10), (ox, top))
            d.text((ox + 4, top - 5), "URBANISMO", 1.8)
            d.text((ox + 4, top - 12), "ESTUDIO EJEMPLO", 3.5, style="URB-B")
            d.text((ox + 4, top - 20), "Avenida de Muestra 5", 2.2)
            d.text((ox + 4, top - 36), "Proyecto: URBANIZACIÓN LAS ACACIAS", 2.2)
            # emblem: three plots in a block
            s = strip
            d.rect((20, 10), (20 + s, top))
            for k in range(3):
                d.rect((20 + s * 0.15 + k * s * 0.24, 10 + s * 0.2), (20 + s * 0.15 + k * s * 0.24 + s * 0.2, 10 + s * 0.8))
        d.define_block(name, (0, 0), build, f"Original title block for a {w} x {h} mm sheet")

    title_block("ROTULO-URB-A1", 841, 594, 55)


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
            d.spline([W(*p) for p in pts], closed=True, layer="URB-CURVAS-MAESTRAS" if master else "URB-CURVAS")
            # label at 45 degrees on the contour
            lp = pts[3]
            d.text(W(*lp), f"{elev}", 6, "MC", rot=-30, layer="URB-CURVAS-TXT")
        d.insert("COTA-PUNTO", W(cx, cy), layer="URB-CURVAS-TXT", COTA="130,00")


def draw_hydrography(d: Draft) -> None:
    rp = river_points()
    d.on("URB-HIDROGRAFIA")
    center = d.spline([W(*p) for p in rp], layer="URB-HIDROGRAFIA")
    north = offset_curve(rp, 22)
    south = offset_curve(rp, -22)
    # water: banks as splines, closed by short end caps, then hatched through a closed polyline outline
    poly = catmull(north, 6) + list(reversed(catmull(south, 6)))
    h = d.handle(d.pline([W(*p) for p in poly], closed=True, layer="URB-HIDROGRAFIA"))
    if h:
        d.hatch(handles=[h], pattern="ZIGZAG", scale=3, layer="URB-VERDE")
    # lake east of the development
    lake = [(1440 + 70 * math.cos(t) * (1 + 0.2 * math.sin(3 * t)), 520 + 105 * math.sin(t) * (1 + 0.15 * math.cos(2 * t)))
            for t in [2 * math.pi * k / 20 for k in range(20)]]
    lh = d.handle(d.spline([W(*p) for p in lake], closed=True, layer="URB-HIDROGRAFIA"))
    if lh:
        d.hatch(handles=[lh], pattern="ZIGZAG", scale=3, layer="URB-VERDE")
    d.text(W(1440, 520), "LAGO DEL SAUCE", 14, "MC", rot=90, layer="URB-ROTULOS", style="URB-B")
    d.text(W(1000, -150), "RÍO CLARO", 22, "MC", rot=-4, layer="URB-ROTULOS", style="URB-B")


def draw_curved_roads(d: Draft) -> dict:
    """Roads with arcs (polyline bulges) whose edges are made by OFFSET; returns handles for the array commands."""
    out = {}
    # Avenida Perimetral Oeste: a gentle arc along the west side of the development
    d.on("URB-EJES-VIA")
    av = d.handle(d.pline([{"p": W(30, 80), "bulge": 0.18}, W(30, 940)], layer="URB-EJES-VIA"))
    out["avenida"] = av
    if av:
        for dist in (6, 9.5):
            for side in (-1, 1):
                d.on("URB-VIAL-BORDE" if dist == 6 else "URB-ACERAS")
                d.x("offset", handle=av, distance=dist, side=list(W(30 + side * 100, 500)), layer="current")
    d.on("URB-VIAL-TXT")
    d.text(W(-8, 500), "AVENIDA PERIMETRAL OESTE", 9, "MC", rot=90, layer="URB-VIAL-TXT")
    # Calle Perimetral Sur with a roundabout where the access road arrives
    d.on("URB-EJES-VIA")
    ps = d.handle(d.line(W(-100, 40), W(1500, 40)))
    if ps:
        for dist in (7,):
            for side in (-1, 1):
                d.on("URB-VIAL-BORDE")
                d.x("offset", handle=ps, distance=dist, side=list(W(700, 40 + side * 20)), layer="current")
    d.on("URB-VIAL-BORDE")
    d.circle(W(700, 40), 24)
    d.circle(W(700, 40), 9)
    d.on("URB-VERDE")
    ih = d.handle(d.circle(W(700, 40), 9))
    if ih:
        d.hatch(handles=[ih], pattern="GRASS", scale=1.2)
    d.on("URB-EJES-VIA")
    d.line(W(700, -180), W(700, 15))
    d.on("URB-VIAL-BORDE")
    for sx in (-7, 7):
        d.line(W(700 + sx, -180), W(700 + sx, 16))
    d.text(W(715, -80), "ACCESO PRINCIPAL", 8, "ML", rot=90, layer="URB-VIAL-TXT")
    d.text(W(260, 52), "CALLE PERIMETRAL SUR", 8, "MC", layer="URB-VIAL-TXT")
    # lamp posts along the avenue with a path array
    d.on("URB-ALUMBRADO")
    lamp = d.handle(d.insert("FAROLA", W(18, 80), layer="URB-ALUMBRADO"))
    if lamp and av:
        d.x("arraypath", handles=[lamp], path=av, count=24, align=False)
    out["roundabout"] = W(700, 40)
    return out


def draw_grid(d: Draft) -> dict:
    """Streets (as the gaps between blocks), blocks with their sidewalk line, centre lines, names."""
    blocks = {}
    d.on("URB-EJES-VIA")
    for x in VX:
        d.line(W(x, 40), W(x, 940))
    for y in HY:
        d.line(W(60, y), W(1340, y))
    for c in range(4):
        for r in range(3):
            x0, x1 = VX[c] + HALF, VX[c + 1] - HALF
            y0, y1 = HY[r] + HALF, HY[r + 1] - HALF
            d.on("URB-MANZANAS")
            h = d.handle(d.rect(W(x0, y0), W(x1, y1), fillet=14))
            d.on("URB-ACERAS")
            d.rect(W(x0 + 3, y0 + 3), W(x1 - 3, y1 - 3), fillet=11)
            blocks[(c, r)] = (x0, y0, x1, y1, h)
    # street names
    d.on("URB-VIAL-TXT")
    for i, x in enumerate(VX):
        for r in range(3):
            d.text(W(x, (HY[r] + HY[r + 1]) / 2), f"CALLE {i + 1}", 8, "MC", rot=90, layer="URB-VIAL-TXT")
    for j, y in enumerate(HY):
        for c in range(4):
            d.text(W((VX[c] + VX[c + 1]) / 2, y), f"CARRERA {'ABCD'[j]}", 8, "MC", layer="URB-VIAL-TXT")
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
                d.on("URB-LOTES")
                d.rect(W(xa, ya), W(xb, yb))
                area = (xb - xa) * (yb - ya)
                d.on("URB-LOTES-TXT")
                cx, cy = (xa + xb) / 2, (ya + yb) / 2
                d.text(W(cx, cy + 3), f"L-{n:03d}", 3.2, "MC", layer="URB-LOTES-TXT")
                d.text(W(cx, cy - 2), f"{area:,.0f} m²".replace(",", "."), 2.2, "MC", layer="URB-LOTES-TXT")
                # house footprint
                hw, hd = min(14, (xb - xa) * 0.5), min(11, (yb - ya) * 0.35)
                d.rect(W(cx - hw / 2, cy - hd / 2 - 12), W(cx + hw / 2, cy + hd / 2 - 12), layer="URB-EDIFICIOS")
    print(f"  residential plots: {n}")


def draw_special_blocks(d: Draft, blocks) -> None:
    # --- central park (block 1,1): grass, a pond, paths, a fountain with a polar array of trees
    x0, y0, x1, y1, _ = blocks[(1, 1)]
    d.on("URB-VERDE")
    ph = d.handle(d.rect(W(x0 + 6, y0 + 6), W(x1 - 6, y1 - 6), fillet=10, layer="URB-VERDE"))
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    pond = [(cx - 60 + 50 * math.cos(t) * (1 + 0.15 * math.sin(2 * t)), cy - 20 + 30 * math.sin(t) * (1 + 0.2 * math.cos(3 * t)))
            for t in [2 * math.pi * k / 16 for k in range(16)]]
    pdh = d.handle(d.spline([W(*p) for p in pond], closed=True, layer="URB-HIDROGRAFIA"))
    d.on("URB-VERDE")
    if ph and pdh:
        d.hatch(handles=[ph, pdh], pattern="GRASS", scale=1.6)
    if pdh:
        d.hatch(handles=[pdh], pattern="ZIGZAG", scale=1.5, layer="URB-HIDROGRAFIA")
    # paths: two crossing diagonals and a ring around the fountain
    d.on("URB-ACERAS")
    d.line(W(x0 + 10, y0 + 10), W(x1 - 10, y1 - 10))
    d.line(W(x0 + 10, y1 - 10), W(x1 - 10, y0 + 10))
    d.circle(W(cx + 45, cy + 40), 30)
    d.circle(W(cx + 45, cy + 40), 6)
    # trees on a ring (polar array of one tree)
    t = d.handle(d.insert("ARBOL-GRANDE", W(cx + 45 + 18, cy + 40), layer="URB-ARBOLES"))
    if t:
        d.x("arraypolar", handles=[t], center=list(W(cx + 45, cy + 40)), count=10, rotate=False)
    for k in range(40):
        d.insert("ARBOL-GRANDE", W(rng_f(k, 1, x0 + 20, x1 - 20), rng_f(k, 2, y0 + 20, y1 - 20)), layer="URB-ARBOLES")
    d.on("URB-ROTULOS")
    d.text(W(cx - 60, cy - 70), "PARQUE CENTRAL", 12, "MC", layer="URB-ROTULOS", style="URB-B")
    d.text(W(cx - 60, cy - 84), "superficie 4,6 ha", 5, "MC", layer="URB-ROTULOS")

    # --- shopping block (block 2,2): building, parking arrays on three sides
    x0, y0, x1, y1, _ = blocks[(2, 2)]
    d.on("URB-COMERCIAL")
    bh = d.handle(d.rect(W(x0 + 70, y0 + 70), W(x1 - 70, y1 - 70), layer="URB-COMERCIAL"))
    if bh:
        d.hatch(handles=[bh], pattern="ANSI31", scale=3, layer="URB-COMERCIAL")
    d.text(W((x0 + x1) / 2, (y0 + y1) / 2), "CENTRO COMERCIAL", 12, "MC", layer="URB-ROTULOS", style="URB-B")
    d.text(W((x0 + x1) / 2, (y0 + y1) / 2 - 14), "uso comercial · 3,1 ha", 5, "MC", layer="URB-ROTULOS")
    st = d.handle(d.insert("PLAZA-APARCA", W(x0 + 10, y0 + 12), layer="URB-APARCAMIENTO"))
    if st:
        d.x("arrayrect", handles=[st], rows=2, cols=22, rowSpacing=5.0, colSpacing=2.5, associative=False)
    st2 = d.handle(d.insert("PLAZA-APARCA", W(x0 + 10, y1 - 22), layer="URB-APARCAMIENTO"))
    if st2:
        d.x("arrayrect", handles=[st2], rows=2, cols=22, rowSpacing=5.0, colSpacing=2.5, associative=False)
    st3 = d.handle(d.insert("PLAZA-APARCA", W(x0 + 12, y0 + 25), rot=90, layer="URB-APARCAMIENTO"))
    if st3:
        d.x("arrayrect", handles=[st3], rows=18, cols=1, rowSpacing=2.5, colSpacing=5.0, axisAngle=0)
    d.on("URB-APARCAMIENTO")
    d.text(W(x0 + 40, y0 + 5), "APARCAMIENTO 88 PLAZAS", 4, "ML", layer="URB-ROTULOS")

    # --- school (block 0,2): building, court with lines, grass
    x0, y0, x1, y1, _ = blocks[(0, 2)]
    d.on("URB-EQUIPAMIENTO")
    d.rect(W(x0 + 30, y0 + 20), W(x0 + 120, y0 + 60), layer="URB-EQUIPAMIENTO")
    d.rect(W(x0 + 60, y0 + 100), W(x0 + 200, y0 + 180), layer="URB-EQUIPAMIENTO")
    d.line(W(x0 + 130, y0 + 100), W(x0 + 130, y0 + 180))
    d.circle(W(x0 + 130, y0 + 140), 12)
    d.text(W(x0 + 75, y0 + 40), "COLEGIO", 8, "MC", layer="URB-ROTULOS", style="URB-B")
    d.text(W(x0 + 130, y0 + 190), "PISTA DEPORTIVA", 5, "MC", layer="URB-ROTULOS")
    gh = d.handle(d.rect(W(x0 + 8, y0 + 8), W(x1 - 8, y1 - 8), fillet=8, layer="URB-VERDE"))
    if gh:
        d.hatch(handles=[gh], pattern="GRASS", scale=1.0, layer="URB-VERDE")


def rng_f(k, salt, lo, hi):
    return lo + ((math.sin(k * 12.9898 + salt * 78.233) * 43758.5453) % 1.0) * (hi - lo)


def draw_street_trees(d: Draft, blocks) -> None:
    """Trees every 18 m around each block, placed with MEASURE on the sidewalk outline."""
    d.on("URB-ARBOLES")
    for (c, r), (x0, y0, x1, y1, bh) in blocks.items():
        h = d.handle(d.rect(W(x0 - 3.5, y0 - 3.5), W(x1 + 3.5, y1 + 3.5), fillet=17, layer="URB-ARBOLES"))
        if h:
            d.x("measure", handle=h, length=18, block="ARBOL")
            d.x("erase", handles=[h])


def draw_boundary_and_coords(d: Draft) -> None:
    bx0, by0, bx1, by1 = BOUNDARY
    d.on("URB-LIMITE")
    d.rect(W(bx0, by0), W(bx1, by1))
    d.text(W((bx0 + bx1) / 2, by1 + 14), "LÍMITE DEL ÁMBITO · 112,6 ha", 14, "MC", layer="URB-ROTULOS", style="URB-B")
    # coordinate crosses every 200 m and labels on the margins
    d.on("URB-COORDENADAS")
    for gx in range(-200, 1801, 200):
        for gy in range(-200, 1601, 200):
            d.line(W(gx - 12, gy), W(gx + 12, gy))
            d.line(W(gx, gy - 12), W(gx, gy + 12))
    for gx in range(-200, 1801, 200):
        d.text(W(gx, -260), f"E {OX + gx:,.0f}".replace(",", " "), 12, "MC", layer="URB-COORDENADAS")
        d.text(W(gx, 1660), f"E {OX + gx:,.0f}".replace(",", " "), 12, "MC", layer="URB-COORDENADAS")
    for gy in range(-200, 1601, 200):
        d.text(W(-250, gy), f"N {OY + gy:,.0f}".replace(",", " "), 12, "MC", rot=90, layer="URB-COORDENADAS")
        d.text(W(1850, gy), f"N {OY + gy:,.0f}".replace(",", " "), 12, "MC", rot=90, layer="URB-COORDENADAS")


def draw_annotations(d: Draft) -> None:
    d.on("URB-ROTULOS")
    d.text(W(800, 1580), "URBANIZACIÓN LAS ACACIAS", 60, "MC", layer="URB-ROTULOS", style="URB-B")
    d.text(W(800, 1500), "PLANO GENERAL DE ORDENACIÓN", 28, "MC", layer="URB-ROTULOS")
    d.text(W(800, 1448), "Sistema de coordenadas proyectado, huso 30N · unidades en metros", 9, "MC", layer="URB-ROTULOS")
    # north arrow
    c = W(1600, 1380)
    d.circle(c, 70, layer="URB-ROTULOS")
    d.solid([(c[0], c[1] + 120), (c[0] - 32, c[1] - 56), (c[0], c[1] - 24)], layer="URB-ROTULOS")
    d.pline([(c[0], c[1] - 24), (c[0] + 32, c[1] - 56), (c[0], c[1] + 120)], layer="URB-ROTULOS")
    d.text((c[0], c[1] + 148), "N", 36, "MC", layer="URB-ROTULOS", style="URB-B")
    # graphic scale bar: 0-100-200-500 m at the south margin
    sx, sy = W(1450, 1280)
    d.on("URB-ROTULOS")
    for k, (a, b) in enumerate(((0, 100), (100, 200), (200, 500))):
        r = d.handle(d.rect((sx + a, sy), (sx + b, sy + 12)))
        if k % 2 == 0 and r:
            d.hatch(handles=[r], pattern="SOLID")
    for m in (0, 100, 200, 500):
        d.text((sx + m, sy - 18), str(m), 9, "MC")
    d.text((sx + 250, sy + 28), "ESCALA GRÁFICA (m)", 10, "MC")
    # notes at a small scale
    d.mtext(W(1500, 1240), "NOTAS\\P1. Curvas de nivel cada 5 m; maestras cada 25 m.\\P2. Parcelas numeradas de forma correlativa.\\P"
            "3. Superficies medidas sobre plano.\\P4. Vegetación existente a mantener fuera del ámbito.", 6, width=330, layer="URB-ROTULOS")
    # frontage dimensions on one block, drawn with a 1:1000 dimension style
    d.on("URB-COTAS")
    x0, y0, x1, y1 = 147, 147, 413, 373
    d.dim(W(x0, y0), W(x1, y0), W((x0 + x1) / 2, y0 - 20))
    d.dim(W(x0, y0), W(x0, y1), W(x0 - 20, (y0 + y1) / 2))
    d.dim(W(x1, y0 + 6), W(x1, y1 - 6), W(x1 + 17, (y0 + y1) / 2))
    # legend swatches and table
    lx, ly = W(1560, 1100)
    d.on("URB-LEYENDA")
    items = [("Parcela residencial", "URB-LOTES", None), ("Zona verde", "URB-VERDE", "GRASS"), ("Agua", "URB-HIDROGRAFIA", "ZIGZAG"),
             ("Equipamiento", "URB-EQUIPAMIENTO", None), ("Comercial", "URB-COMERCIAL", "ANSI31"), ("Aparcamiento", "URB-APARCAMIENTO", None)]
    d.text((lx, ly + 40), "LEYENDA", 22, "ML", layer="URB-LEYENDA", style="URB-B")
    for k, (txt, lay, pat) in enumerate(items):
        y = ly - k * 30
        r = d.handle(d.rect((lx, y - 18), (lx + 36, y + 2), layer=lay))
        if pat and r:
            d.hatch(handles=[r], pattern=pat, scale=2, layer=lay)
        d.text((lx + 50, y - 8), txt, 12, "ML", layer="URB-LEYENDA")
    d.x("tablestyle", name="URBANISMO", textHeight=11, current=True)
    for cs in ("Title", "Header", "Data"):
        d.x("tablestyle.cellstyle", name=cs, textStyle="URB", align="MC")
    res = d.x("table", at=list(W(1560, 880)), rows=5, cols=1, rowHeight=24, colWidth=130, title="CUADRO DE SUPERFICIES",
              header=["USO"], cells=[["Residencial"], ["Equipamiento"], ["Comercial"], ["Zonas verdes"], ["Viario"]])
    th = d.handle(res)
    if th:
        d.x("table.insertcol", handle=th, width=70)
        d.x("table.insertcol", handle=th, width=70)
        d.x("table.merge", handle=th, row=0, col=0, rows=1, cols=3)
        for c, t in enumerate(("USO", "SUP. (ha)", "%")):
            d.x("table.set", handle=th, row=1, col=c, text=t)
        data = [("Residencial", "62,4", "55,4"), ("Equipamiento", "4,8", "4,3"), ("Comercial", "3,1", "2,8"),
                ("Zonas verdes", "12,6", "11,2"), ("Viario", "29,7", "26,3")]
        for r, row in enumerate(data):
            for c, t in enumerate(row):
                d.x("table.set", handle=th, row=r + 2, col=c, text=t)


# ---------------------------------------------------------------------------------------------
# Layouts
# ---------------------------------------------------------------------------------------------
def viewport(d: Draft, layout: str, p1, p2, center, scale):
    d.on("RTL-VIEWPORTS")
    res = d.x("mview", p1=list(p1), p2=list(p2), layout=layout)
    vh = res["viewports"][0] if res else None
    if vh:
        d.x("viewport.set", handle=vh, scale=scale, center=list(center), locked=True)


def new_layout(d: Draft, name: str, attribs: dict) -> None:
    d.e.x("layout.new", name=name, viewport=False)
    d.e.x("layout.set", name=name)
    d.e.x("pagesetup", layout=name, paper="A1", landscape=True, margins=[0, 0, 0, 0], plotStyleTable="monochrome.ctb")
    d.insert("ROTULO-URB-A1", (0, 0), layer="RTL-MARCO", **attribs)


def build_layouts(d: Draft) -> list[str]:
    n1 = "A1-01 PLANO GENERAL"
    new_layout(d, n1, dict(TITULO="PLANO GENERAL 1:5000", PROMOTOR="Cooperativa Las Acacias", UNIDADES="metros", ESCALA="1:5000 / 1:1000",
                           FECHA="04/11/2026", HOJA="U-01 / 02", DIBUJADO="E. Ejemplo", REVISADO="R. Muestra", SISTEMA="UTM 30N"))
    viewport(d, n1, (25, 75), (450, 584), (OX + 800, OY + 600), 0.2)  # model units are metres: 0.2 mm of paper per metre = 1:5000
    viewport(d, n1, (455, 75), (835, 584), (OX + 560, OY + 500), 1.0)  # 1 mm per metre = 1:1000
    d.on("URB-ROTULOS")
    d.text((25, 70), "PLANO GENERAL  1:5000", 4, "L", layer="URB-ROTULOS", style="URB-B")
    d.text((455, 70), "DETALLE DEL PARQUE CENTRAL  1:1000", 4, "L", layer="URB-ROTULOS", style="URB-B")
    n2 = "A1-02 DETALLE MANZANA"
    new_layout(d, n2, dict(TITULO="DETALLE DE MANZANA 1:500", PROMOTOR="Cooperativa Las Acacias", UNIDADES="metros", ESCALA="1:500",
                           FECHA="04/11/2026", HOJA="U-02 / 02", DIBUJADO="E. Ejemplo", REVISADO="R. Muestra", SISTEMA="UTM 30N"))
    viewport(d, n2, (25, 75), (835, 584), (OX + 280, OY + 260), 2.0)  # 2 mm per metre = 1:500
    return [n1, n2]


def main() -> int:
    args = common.parse_args("urbanizacion")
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
    common.finish(e, args, "urbanizacion", layouts)
    e.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
