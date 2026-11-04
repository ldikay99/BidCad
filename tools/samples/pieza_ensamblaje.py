#!/usr/bin/env python3
"""pieza-ensamblaje.dxf: a bearing housing (pillow block) and its assembly, drawn with BidCad.

Sheet 1 (A1, 2:1): three orthographic views (first-angle projection), two sections with hatch,
tolerances, ordinate and baseline dimensions, feature control frames, roughness marks.
Sheet 2 (A3, 1:1): assembly front view, full section, isometric view, balloons and a bill of materials.
Units: millimetres. Notes are in Spanish; code and comments are in English.
"""
from __future__ import annotations

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "lib"))

import common  # noqa: E402
from draft import Draft, polar  # noqa: E402

# ---------------------------------------------------------------------------------------------
# Part geometry (housing): X right, Y depth (front face at y = 0), Z up
# ---------------------------------------------------------------------------------------------
PW, PD, PT = 120, 70, 14          # base plate
ZC, RO = 50, 36                   # bore axis height (z) and boss outer radius
BX1, BX2 = 60 - RO, 60 + RO       # boss flat sides
BY1, BY2 = 20, 50                 # boss extent in y
BORE1, BORE2 = 26, 22             # bore radii: bearing seat (D 52) and clearance (D 44)
SEAT_END = 35                     # the seat is 15 deep: y 20..35
HOLES = [(14, 11), (106, 11), (14, 59), (106, 59)]  # plate holes, D 9
TAPS = [(29, ZC), (91, ZC)]       # M6 tapped holes in the front face of the boss (x, z)

# model-space origins of the views on sheet 1 (2:1) and on the assembly sheet (1:1)
FY0 = 118                          # front view baseline (the top view sits below it: first angle)
LX0 = 230                          # left view: sheet x = LX0 - y
SAX0 = 330                         # section A-A: sheet x = SAX0 - y
BBX0 = 170                         # section B-B: top-view orientation, shifted right
AO = 500                           # the assembly sheet lives at x >= 500

LAYERS = [
    ("MEC-CONTORNO", 7, None, 0.50),
    ("MEC-OCULTO", 8, "HIDDEN", 0.25),
    ("MEC-EJES", 1, "CENTER", 0.18),
    ("MEC-ROSCA", 9, None, 0.18),
    ("MEC-RAYADO", 8, None, 0.13),
    ("MEC-COTAS", 3, None, 0.18),
    ("MEC-TOLERANCIAS", 6, None, 0.25),
    ("MEC-TEXTO", 7, None, 0.18),
    ("MEC-SIMBOLOS", 4, None, 0.25),
    ("MEC-CORTE", 1, "PHANTOM", 0.35),
    ("MEC-ISO", 7, None, 0.35),
    ("MEC-ISO-FINO", 9, None, 0.18),
    ("MEC-GLOBOS", 2, None, 0.25),
    ("MEC-COMP-COJINETE", 5, None, 0.35),
    ("MEC-COMP-EJE", 30, None, 0.35),
    ("MEC-COMP-TAPA", 150, None, 0.35),
    ("MEC-COMP-TORNILLO", 34, None, 0.35),
    ("RTL-MARCO", 7, None, 0.35),
    ("RTL-VIEWPORTS", 8, None, 0.09),
]


def setup(d: Draft) -> None:
    e = d.e
    e.x("units", lunits=2, luprec=2, insunits=4)
    e.x("style", name="MEC", font="LiberationSans-Regular.ttf", current=True)
    e.x("style", name="MEC-B", font="LiberationSans-Bold.ttf")
    e.x("linetype", names=["CENTER", "HIDDEN", "PHANTOM", "DASHDOT"])
    e.x("ltscale", scale=0.5)
    e.x("layer.apply", create=[dict(name=n, color=c, lineweight=lw, **({"linetype": lt} if lt else {})) for n, c, lt, lw in LAYERS],
        current="MEC-CONTORNO")
    d.layer = "MEC-CONTORNO"
    e.x("layer.set", name="RTL-VIEWPORTS", plot=False)
    # dimension styles: text 2.5 mm on paper at 2:1 (scale 0.5) and at 1:1 (scale 1)
    for name, sc in (("MEC2", 0.5), ("MEC1", 1.0)):
        e.x("dimstyle", name=name, current=False, DIMSCALE=sc, DIMASZ=3.0, DIMDEC=2, DIMEXO=1.0, DIMEXE=1.5, DIMTAD=1, DIMGAP=1.0,
            DIMTXSTY="MEC", DIMTXT=2.5, DIMZIN=8, DIMDLI=8.0, DIMTDEC=2, DIMTZIN=8, DIMDSEP=",", DIMCEN=0)
    e.x("dimstyle", name="MEC2", current=True)


# ---------------------------------------------------------------------------------------------
# Blocks: datum, roughness mark, balloon, title blocks
# ---------------------------------------------------------------------------------------------
def define_blocks(d: Draft) -> None:
    def datum():
        d.solid([(0, 0), (-1.8, -3.1), (1.8, -3.1)])
        d.line((0, -3.1), (0, -6))
        d.rect((-2.5, -11), (2.5, -6))
        d.attdef("LETRA", (-1.1, -9.9), 3.0, default="A")
    d.define_block("DATUM", (0, 0), datum, "Datum feature symbol")

    def rough():
        d.lines([(-3, 5), (0, 0), (3, 5), (8, 5)])
        d.attdef("RA", (4.5, 5.6), 2.0, default="Ra 1,6")
    d.define_block("RUGOSIDAD", (0, 0), rough, "Surface roughness mark")

    for n in range(1, 8):  # one balloon block per item: a multileader cannot set attribute values on its block content
        def balloon(n=n):
            d.circle((0, 0), 4.2)
            d.text((0, 0), str(n), 3.0, "MC")
        d.define_block(f"GLOBO-{n}", (0, 0), balloon, f"Item balloon {n}")

    def sectionmark():
        d.circle((0, 0), 3.6)
        d.attdef("ID", (-1.1, -1.1), 3.0, default="A")
    d.define_block("MARCA-CORTE", (0, 0), sectionmark, "Section label")

    for name, w, h, strip in (("ROTULO-MEC-A1", 841, 594, 55), ("ROTULO-MEC-A2", 594, 420, 50)):
        define_title_block(d, name, w, h, strip)


def define_title_block(d: Draft, name: str, w: int, h: int, strip: int) -> None:
    def build():
        right, top = w - 10, 10 + strip
        d.rect((20, 10), (right, h - 10))
        d.line((20, top), (right, top))
        fw = 60 if w > 700 else 45          # width of each of the three small fields
        c0 = right - 3 * fw
        mid = 10 + strip / 2
        d.line((c0, mid), (right, mid))
        for k in range(3):
            if k:
                d.line((c0 + fw * k, 10), (c0 + fw * k, top))
        d.line((c0, 10), (c0, top))
        for k, (tag, lab) in enumerate((("ESCALA", "ESCALA"), ("FECHA", "FECHA"), ("HOJA", "HOJA"))):
            xx = c0 + fw * k + 2
            d.text((xx, top - 5), lab, 1.8)
            d.attdef(tag, (xx, top - 13), 3.5, default=lab)
        for k, (tag, lab) in enumerate((("DIBUJADO", "DIBUJADO"), ("REVISADO", "REVISADO"), ("MASA", "MASA"))):
            xx = c0 + fw * k + 2
            d.text((xx, mid - 5), lab, 1.8)
            d.attdef(tag, (xx, mid - 13), 3.0, default=lab)
        tx = c0 - (190 if w > 700 else 150)  # title column
        d.line((tx, 10), (tx, top))
        d.text((tx + 3, top - 5), "TÍTULO", 1.8)
        d.attdef("TITULO", (tx + 3, top - 16), 6.0 if w > 700 else 5.0, default="TITULO")
        d.line((tx, mid), (c0, mid))
        d.text((tx + 3, mid - 5), "MATERIAL", 1.8)
        d.attdef("MATERIAL", (tx + 3, mid - 13), 3.5, default="MATERIAL")
        d.text((tx + 3 + 80, mid - 5), "TOLERANCIAS", 1.8)
        d.attdef("TOLERANCIAS", (tx + 3 + 80, mid - 13), 3.5, default="ISO 2768-m")
        ox = 20 + strip
        d.line((ox, 10), (ox, top))
        d.line((ox + 90, 10), (ox + 90, top))
        d.text((ox + 4, top - 5), "ESTUDIO DE INGENIERÍA", 1.8)
        d.text((ox + 4, top - 12), "EJEMPLO MECÁNICA", 3.5, style="MEC-B")
        d.text((ox + 4, top - 20), "Avenida de Muestra 5", 2.2)
        d.text((ox + 92, top - 5), "CÓDIGO", 1.8)
        d.attdef("CODIGO", (ox + 94, top - 13), 3.5, default="CODIGO")
        # first-angle projection symbol (a truncated cone seen from the front and from the left)
        sx, sy = 20 + strip / 2, 10 + strip / 2
        s = strip * 0.16
        d.lines([(sx - 1.8 * s, sy - s), (sx - 1.8 * s, sy + s), (sx - 0.9 * s, sy + 0.55 * s), (sx - 0.9 * s, sy - 0.55 * s)], closed=True)
        d.circle((sx + 1.3 * s, sy), s)
        d.circle((sx + 1.3 * s, sy), s * 0.55)
        d.line((sx + 0.1 * s, sy), (sx + 2.7 * s, sy))
        d.rect((20, 10), (20 + strip, top))
    d.define_block(name, (0, 0), build, f"Original title block for a {w} x {h} mm sheet")


# ---------------------------------------------------------------------------------------------
# Orthographic views of the housing
# ---------------------------------------------------------------------------------------------
def front(x: float, z: float, ox: float = 0):
    return (ox + x, FY0 + z)


def top(x: float, y: float, ox: float = 0):
    return (ox + x, y)


def left(y: float, z: float, ox: float = LX0):
    return (ox - y, FY0 + z)


def draw_front(d: Draft, ox: float = 0) -> None:
    F = lambda x, z: front(x, z, ox)
    d.on("MEC-CONTORNO")
    d.pline([F(0, 0), F(PW, 0), F(PW, PT), F(BX2 + 4, PT)], closed=False)
    d.arc(F(BX2 + 4, PT + 4), 4, 180, 270)
    d.pline([F(BX2, PT + 4), F(BX2, ZC)])
    d.arc(F(60, ZC), RO, 0, 180)
    d.pline([F(BX1, ZC), F(BX1, PT + 4)])
    d.arc(F(BX1 - 4, PT + 4), 4, 270, 360)
    d.pline([F(BX1 - 4, PT), F(0, PT), F(0, 0)])
    # bore and shoulder, seen on the front face of the boss
    d.circle(F(60, ZC), BORE1)
    d.circle(F(60, ZC), BORE2)
    # tapped holes M6: minor diameter continuous, major diameter as a thin 3/4 arc
    for x, z in TAPS:
        d.circle(F(x, z), 2.5)
        d.arc(F(x, z), 3.0, 0, 270, layer="MEC-ROSCA")
        d.on("MEC-CONTORNO")
    # plate holes hidden behind the front face
    d.on("MEC-OCULTO")
    for hx, hy in HOLES[:2]:
        d.line(F(hx - 4.5, 0), F(hx - 4.5, PT))
        d.line(F(hx + 4.5, 0), F(hx + 4.5, PT))
    # centre lines
    d.on("MEC-EJES")
    d.line(F(60, -5), F(60, 95))
    d.line(F(60 - 34, ZC), F(60 + 34, ZC))
    d.line(F(60 - 40, ZC), F(60 - 38, ZC))
    for x, z in TAPS:
        d.line(F(x - 6, z), F(x + 6, z))
        d.line(F(x, z - 6), F(x, z + 6))
    for hx, hy in HOLES[:2]:
        d.line(F(hx, -4), F(hx, PT + 4))
    d.line(F(-6, ZC), F(PW + 6, ZC))


def draw_top(d: Draft, ox: float = 0) -> None:
    T = lambda x, y: top(x, y, ox)
    d.on("MEC-CONTORNO")
    d.rect(T(0, 0), T(PW, PD), fillet=6)
    for hx, hy in HOLES:
        d.circle(T(hx, hy), 4.5)
    d.rect(T(BX1, BY1), T(BX2, BY2))
    d.line(T(BX1 - 4, BY1), T(BX1 - 4, BY2), layer="MEC-ROSCA")
    d.line(T(BX2 + 4, BY1), T(BX2 + 4, BY2), layer="MEC-ROSCA")
    d.on("MEC-OCULTO")
    d.pline([T(60 - BORE1, BY1), T(60 - BORE1, SEAT_END), T(60 - BORE2, SEAT_END), T(60 - BORE2, BY2)])
    d.pline([T(60 + BORE1, BY1), T(60 + BORE1, SEAT_END), T(60 + BORE2, SEAT_END), T(60 + BORE2, BY2)])
    for x, _ in TAPS:
        d.line(T(x - 2.5, BY1), T(x - 2.5, BY1 + 12))
        d.line(T(x + 2.5, BY1), T(x + 2.5, BY1 + 12))
    d.on("MEC-EJES")
    d.line(T(60, -6), T(60, PD + 6))
    d.line(T(-6, 35), T(PW + 6, 35))
    for hx, hy in HOLES:
        d.line(T(hx - 7, hy), T(hx + 7, hy))
        d.line(T(hx, hy - 7), T(hx, hy + 7))


def draw_left(d: Draft, ox: float = LX0) -> None:
    Lf = lambda y, z: left(y, z, ox)
    d.on("MEC-CONTORNO")
    d.rect(Lf(0, 0), Lf(PD, PT))
    d.rect(Lf(BY1, PT), Lf(BY2, ZC + RO))
    d.line(Lf(BY1, PT + 4), Lf(BY2, PT + 4), layer="MEC-ROSCA")
    d.on("MEC-OCULTO")
    for z in (ZC - BORE1, ZC + BORE1):
        d.line(Lf(BY1, z), Lf(SEAT_END, z))
    for z in (ZC - BORE2, ZC + BORE2):
        d.line(Lf(SEAT_END, z), Lf(BY2, z))
    d.line(Lf(SEAT_END, ZC - BORE1), Lf(SEAT_END, ZC - BORE2))
    d.line(Lf(SEAT_END, ZC + BORE1), Lf(SEAT_END, ZC + BORE2))
    for z in (ZC - 2.5, ZC + 2.5):
        d.line(Lf(BY1, z), Lf(BY1 + 12, z))
    for hx, hy in HOLES[:1] + HOLES[2:3]:
        d.line(Lf(hy - 4.5, 0), Lf(hy - 4.5, PT))
        d.line(Lf(hy + 4.5, 0), Lf(hy + 4.5, PT))
    d.on("MEC-EJES")
    d.line(Lf(35, -5), Lf(35, 95))
    d.line(Lf(-6, ZC), Lf(PD + 6, ZC))


def section_housing_polys():
    """The housing cut at x = 60, in (y, z): the base with the lower half of the bore and the arch above it."""
    lower = [(0, 0), (PD, 0), (PD, PT), (BY2, PT), (BY2, ZC - BORE2), (SEAT_END, ZC - BORE2), (SEAT_END, ZC - BORE1),
             (BY1, ZC - BORE1), (BY1, PT), (0, PT)]
    upper = [(BY1, ZC + BORE1), (SEAT_END, ZC + BORE1), (SEAT_END, ZC + BORE2), (BY2, ZC + BORE2), (BY2, ZC + RO), (BY1, ZC + RO)]
    return lower, upper


def hatch_poly(d: Draft, pts, to_pt, angle=0.0, scale=0.4, layer="MEC-CONTORNO", pattern="ANSI31"):
    d.on(layer)
    h = d.handle(d.pline([to_pt(*p) for p in pts], closed=True))
    d.on("MEC-RAYADO")
    if h:
        d.hatch(handles=[h], pattern=pattern, scale=scale, angle=angle)


def draw_section_aa(d: Draft, ox: float = SAX0, assembly: bool = False) -> None:
    S = lambda y, z: (ox - y, FY0 + z)
    lower, upper = section_housing_polys()
    hatch_poly(d, lower, S)
    hatch_poly(d, upper, S)
    d.on("MEC-EJES")
    d.line(S(-8, ZC), S(PD + 8, ZC))
    d.line(S(35, -5), S(35, 95))
    if not assembly:
        d.on("MEC-ROSCA")
        d.line(S(BY1, PT + 4), S(BY2, PT + 4))
        return
    # bearing (inner race, outer race, one ball per side), 15 wide in the seat
    for sgn in (-1, 1):
        zc = lambda dz: ZC + sgn * dz
        outer = [(BY1, zc(BORE1)), (SEAT_END, zc(BORE1)), (SEAT_END, zc(21)), (BY1, zc(21))]
        inner = [(BY1, zc(16.5)), (SEAT_END, zc(16.5)), (SEAT_END, zc(12.5)), (BY1, zc(12.5))]
        hatch_poly(d, outer, S, angle=90, scale=0.4, layer="MEC-COMP-COJINETE", pattern="ANSI31")
        hatch_poly(d, inner, S, angle=90, scale=0.4, layer="MEC-COMP-COJINETE", pattern="ANSI31")
        d.circle(S(27.5, zc(18.75)), 2.2, layer="MEC-COMP-COJINETE")
    # cover (item 4)
    hatch_poly(d, [(12, PT), (BY1, PT), (BY1, ZC - 15), (12, ZC - 15)], S, angle=0, scale=0.25, layer="MEC-COMP-TAPA", pattern="ANSI32")
    hatch_poly(d, [(12, ZC + 15), (BY1, ZC + 15), (BY1, ZC + RO), (12, ZC + RO)], S, angle=0, scale=0.25, layer="MEC-COMP-TAPA", pattern="ANSI32")
    # retaining ring (item 7), solid
    for sgn in (-1, 1):
        d.on("MEC-COMP-EJE")
        pts = [(SEAT_END, ZC + sgn * 12.5), (SEAT_END + 2, ZC + sgn * 12.5), (SEAT_END + 2, ZC + sgn * 15), (SEAT_END, ZC + sgn * 15)]
        h = d.handle(d.pline([S(*p) for p in pts], closed=True))
        if h:
            d.hatch(handles=[h], pattern="SOLID")
    # shaft D25 x 68 with 1 x 45 chamfers (not hatched: solid shaft)
    d.on("MEC-COMP-EJE")
    y0, y1 = -4, 64
    d.pline([S(y0, ZC - 11.5), S(y0 + 1, ZC - 12.5), S(y1 - 1, ZC - 12.5), S(y1, ZC - 11.5), S(y1, ZC + 11.5), S(y1 - 1, ZC + 12.5),
             S(y0 + 1, ZC + 12.5), S(y0, ZC + 11.5)], closed=True)
    # tapped hole of the cover screws is not in this plane; show the screw heads beyond as hidden-free outlines
    d.on("MEC-CONTORNO")


def draw_section_bb(d: Draft, ox: float = BBX0, oy: float = 0) -> None:
    """Section B-B: the plane z = 50 seen from above, with the tapped holes cut along their axes."""
    S = lambda x, y: (ox + x, oy + y)
    for sgn in (-1, 1):
        def X(dx):
            return 60 + sgn * dx
        pts = [(X(36), BY1), (X(33), BY1), (X(33), 32), (X(28), 32), (X(28), BY1), (X(26), BY1), (X(26), SEAT_END), (X(22), SEAT_END), (X(22), BY2), (X(36), BY2)]
        hatch_poly(d, pts, S)
        d.on("MEC-ROSCA")  # major diameter of the thread, thin line
        d.line(S(X(34), BY1), S(X(34), 30))
    d.on("MEC-EJES")
    d.line(S(60, BY1 - 8), S(60, BY2 + 8))
    for x, _ in TAPS:
        d.line(S(x, BY1 - 5), S(x, 36))


# ---------------------------------------------------------------------------------------------
# Dimensions, tolerances and notes of sheet 1
# ---------------------------------------------------------------------------------------------
def draw_sheet1_annotations(d: Draft) -> None:
    e = d.e
    d.on("MEC-COTAS")
    # front view: overall, hole pitch, boss width; heights as a baseline chain on the left
    d.dim(front(0, 0), front(PW, 0), (60, FY0 - 9))
    r = d.dim(front(14, 0), front(106, 0), (60, FY0 - 20))
    h92 = d.handle(r)
    if h92:
        e.x("dimoverride", handles=[h92], DIMTOL=True, DIMTP=0.1, DIMTM=0.1)
    d.dim(front(BX1, PT), front(BX2, PT), (60, FY0 + ZC + RO + 10))
    d.dim(front(0, 0), front(0, PT), (-12, FY0 + 7))
    e.x("dimbaseline", points=[front(0, ZC), front(0, ZC + RO)])
    # bore: diameter with a fit class
    c = front(60, ZC)
    pt_ = polar(c, BORE1, 135)
    rd = d.x("dimdiameter", center=list(c), point=[pt_[0], pt_[1]])
    hd = d.handle(rd)
    if hd:
        e.x("properties.set", handles=[hd], textOverride="Ø52 H7")
    pt2 = polar(c, BORE2, 55)
    rd2 = d.x("dimdiameter", center=list(c), point=[pt2[0], pt2[1]])
    hd2 = d.handle(rd2)
    if hd2:
        e.x("properties.set", handles=[hd2], textOverride="Ø44")
    # top view: ordinate dimensions from the corner of the plate, overall size, corner radius, hole diameter
    for hx, hy in HOLES[:2]:
        d.x("dimordinate", feature=list(top(hx, hy)), leader=list(top(hx, -11)), xtype=True)
    d.x("dimordinate", feature=list(top(60, 35)), leader=list(top(60, -11)), xtype=True)
    d.x("dimordinate", feature=list(top(PW, 0)), leader=list(top(PW, -11)), xtype=True)
    d.x("dimordinate", feature=list(top(14, 11)), leader=list(top(-12, 11)), xtype=False)
    d.x("dimordinate", feature=list(top(14, 59)), leader=list(top(-12, 59)), xtype=False)
    d.x("dimordinate", feature=list(top(0, PD)), leader=list(top(-12, PD)), xtype=False)
    d.dim(top(PW, 0), top(PW, PD), (PW + 14, 35))
    rr = d.x("dimradius", center=list(top(6, 6)), point=list(polar(top(6, 6), 6, 225)))
    rh = d.x("dimdiameter", center=list(top(106, 59)), point=list(polar(top(106, 59), 4.5, 45)))
    hh = d.handle(rh)
    if hh:
        e.x("properties.set", handles=[hh], textOverride="4x Ø9 H12")
    # left view: depth of the boss with an unequal tolerance, depth of the seat, overall depth
    d.dim(left(BY2, PT), left(BY1, PT), (LX0 - 35, FY0 + ZC + RO + 10), rotation=0)
    hdep = d.handle(d.dim(left(PD, 0), left(0, 0), (LX0 - 35, FY0 - 9)))
    d.dim(left(SEAT_END, ZC + BORE1), left(BY1, ZC + BORE1), (LX0 - 27, FY0 + ZC + 40))
    d.dim(left(0, 0), left(0, ZC), (LX0 + 11, FY0 + 25), rotation=90)
    # section B-B: depth of the thread
    d.dim((BBX0 + 29 - 2.5, 20), (BBX0 + 29 - 2.5, 32), (BBX0 + 14, 26), rotation=90)

    # --- feature control frames (tolerance command) and datum symbols
    d.on("MEC-TOLERANCIAS")
    d.x("tolerance", at=list(front(PW + 16, -9)), symbol="flatness", tol1="0.05")
    d.x("tolerance", at=list(left(BY1 - 28, ZC + 60)), symbol="perpendicularity", tol1="0.05", datums=["A"])
    d.x("tolerance", at=list(top(PW + 20, 62)), symbol="position", tol1="%%c0.2(M)", datums=["A", "B"])
    d.x("leader", points=[list(front(108, 0)), list(front(PW + 10, -9)), list(front(PW + 16, -9))])
    d.x("leader", points=[list(left(BY1, ZC + 30)), list(left(BY1 - 22, ZC + 60)), list(left(BY1 - 28, ZC + 60))])
    d.x("leader", points=[list(top(106, 59)), list(top(PW + 14, 62)), list(top(PW + 20, 62))])
    d.insert("DATUM", front(95, 0), layer="MEC-SIMBOLOS", LETRA="A")
    d.insert("DATUM", top(0, 20), rot=90, layer="MEC-SIMBOLOS", LETRA="B")
    # roughness marks
    d.insert("RUGOSIDAD", front(30, 0), layer="MEC-SIMBOLOS", RA="Ra 6,3")
    d.insert("RUGOSIDAD", left(BY1, ZC + BORE1 + 8), layer="MEC-SIMBOLOS", RA="Ra 1,6")

    # --- section cut markers on the front view (A-A vertical, B-B horizontal)
    d.on("MEC-CORTE")
    d.line(front(60, -12), front(60, ZC + RO + 14))
    d.line(front(-18, ZC + 10), front(PW + 18, ZC + 10))
    d.on("MEC-SIMBOLOS")
    for y_end in (-12, ZC + RO + 14):
        d.line(front(60, y_end), front(66, y_end))
        d.solid([front(66, y_end), front(62, y_end + 1.4), front(62, y_end - 1.4)], layer="MEC-SIMBOLOS")
    for xe in (-18, PW + 18):
        d.line(front(xe, ZC + 10), front(xe, ZC + 4))
        d.solid([front(xe, ZC + 4), front(xe - 1.4, ZC + 8), front(xe + 1.4, ZC + 8)], layer="MEC-SIMBOLOS")
    d.insert("MARCA-CORTE", front(60, -17), layer="MEC-SIMBOLOS", ID="A")
    d.insert("MARCA-CORTE", front(60, ZC + RO + 19), layer="MEC-SIMBOLOS", ID="A")
    d.insert("MARCA-CORTE", front(-24, ZC + 10), layer="MEC-SIMBOLOS", ID="B")
    d.insert("MARCA-CORTE", front(PW + 24, ZC + 10), layer="MEC-SIMBOLOS", ID="B")

    # --- view titles
    d.on("MEC-TEXTO")
    d.text(front(60, ZC + RO + 24), "VISTA FRONTAL", 3.2, "MC", style="MEC-B")
    d.text(top(60, -22), "VISTA SUPERIOR", 3.2, "MC", style="MEC-B")
    d.text((LX0 - 35, FY0 + ZC + RO + 24), "VISTA IZQUIERDA", 3.2, "MC", style="MEC-B")
    d.text((SAX0 - 35, FY0 + ZC + RO + 24), "SECCIÓN A-A", 3.2, "MC", style="MEC-B")
    d.text((BBX0 + 60, -22), "SECCIÓN B-B", 3.2, "MC", style="MEC-B")
    d.x("mleader", points=[list(top(BBX0 + 29, 26)), list(top(BBX0 + 40, 58)), list(top(BBX0 + 46, 58))], text="2x M6-6H ▽ 12", leaderType="straight")
    d.mtext((SAX0 - 120, FY0 - 28), "NOTAS\\P1. Tolerancias generales ISO 2768-m.\\P2. Romper aristas vivas 0,5 mm.\\P3. Material: fundición gris EN-GJL-250.\\P"
            "4. Rugosidad general Ra 12,5 salvo indicación.\\P5. Proyección en primer diedro.", 2.5, width=95, layer="MEC-TEXTO")


# ---------------------------------------------------------------------------------------------
# Isometric view of the assembly
# ---------------------------------------------------------------------------------------------
C30, S30 = math.cos(math.radians(30)), 0.5


def iso(x: float, y: float, z: float, ox: float, oy: float):
    return (ox + (x + y) * C30, oy + (y - x) * S30 + z)


def iso_ellipse(c3, plane: str, r: float, ox: float, oy: float):
    """Centre, semi-major vector and axis ratio of the isometric image of a circle of radius r."""
    cx, cy = iso(*c3, ox, oy)
    if plane == "y":      # circle in an X-Z plane
        A, B = (C30 * r, -S30 * r), (0.0, r)
    elif plane == "z":    # circle in an X-Y plane
        A, B = (C30 * r, -S30 * r), (C30 * r, S30 * r)
    else:                 # circle in a Y-Z plane
        A, B = (C30 * r, S30 * r), (0.0, r)
    e11, e22 = A[0] ** 2 + B[0] ** 2, A[1] ** 2 + B[1] ** 2
    e12 = A[0] * A[1] + B[0] * B[1]
    tr, det = e11 + e22, e11 * e22 - e12 ** 2
    disc = math.sqrt(max(tr * tr / 4 - det, 0))
    l1, l2 = tr / 2 + disc, max(tr / 2 - disc, 1e-9)
    phi = 0.5 * math.atan2(2 * e12, e11 - e22)
    a = math.sqrt(l1)
    return (cx, cy), (a * math.cos(phi), a * math.sin(phi)), math.sqrt(l2 / l1)


def rounded_rect(x0, y0, x1, y1, r, n=6):
    pts = []
    for (cx, cy, a0) in ((x1 - r, y1 - r, 0), (x0 + r, y1 - r, 90), (x0 + r, y0 + r, 180), (x1 - r, y0 + r, 270)):
        for k in range(n + 1):
            a = math.radians(a0 + 90 * k / n)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def draw_iso(d: Draft, ox: float, oy: float) -> None:
    P = lambda x, y, z: iso(x, y, z, ox, oy)
    E = lambda c3, plane, r, **kw: d.ellipse(*iso_ellipse(c3, plane, r, ox, oy)[:1], iso_ellipse(c3, plane, r, ox, oy)[1],
                                            iso_ellipse(c3, plane, r, ox, oy)[2], **kw)
    d.on("MEC-ISO")
    # base plate: top outline and visible side faces
    outline = rounded_rect(0, 0, PW, PD, 6)
    d.pline([P(x, y, PT) for x, y in outline], closed=True)
    d.line(P(6, 0, 0), P(PW - 6, 0, 0))
    d.line(P(PW, 6, 0), P(PW, PD - 6, 0))
    for (x, y) in ((6, 0), (PW - 6, 0)):
        d.line(P(x, y, PT), P(x, y, 0))
    for (x, y) in ((PW, 6), (PW, PD - 6)):
        d.line(P(x, y, PT), P(x, y, 0))
    arc_pts = lambda cx, cy, a0, a1, z: [P(cx + 6 * math.cos(math.radians(a)), cy + 6 * math.sin(math.radians(a)), z) for a in range(a0, a1 + 1, 15)]
    d.pline(arc_pts(PW - 6, 6, -90, 0, 0))
    d.pline(arc_pts(6, 6, 180, 270, 0))
    for hx, hy in HOLES:
        E((hx, hy, PT), "z", 4.5)
    # bolt heads (item 6): short cylinders D13 x 8 on the plate holes
    for hx, hy in HOLES:
        E((hx, hy, PT + 8), "z", 6.5)
        E((hx, hy, PT + 8), "z", 2.5, layer="MEC-ISO-FINO")
        d.on("MEC-ISO")
        for sgn in (-1, 1):
            # silhouette lines of the cylinder: at the extremes of the ellipse along the screen-horizontal axis
            xx = hx + sgn * 6.5 * 0.7071
            yy = hy - sgn * 6.5 * 0.7071
            d.line(P(xx, yy, PT), P(xx, yy, PT + 8))
    # boss + cover as one U extrusion from y = 12 to y = 50
    y_front, y_back = 12, BY2
    U = lambda y: [P(BX1, y, PT), P(BX1, y, ZC)]
    d.line(*U(y_front))
    d.line(P(BX2, y_front, PT), P(BX2, y_front, ZC))
    arc3 = lambda y, a0, a1, step=6: [P(60 + RO * math.cos(math.radians(a)), y, ZC + RO * math.sin(math.radians(a))) for a in range(a0, a1 + 1, step)]
    d.spline(arc3(y_front, 0, 180), closed=False)
    d.spline(arc3(y_back, 0, 135), closed=False)
    d.line(P(60 + RO * math.cos(math.radians(135)), y_front, ZC + RO * math.sin(math.radians(135))),
           P(60 + RO * math.cos(math.radians(135)), y_back, ZC + RO * math.sin(math.radians(135))))
    d.line(P(BX2, y_front, PT), P(BX2, y_back, PT))
    d.line(P(BX2, y_back, PT), P(BX2, y_back, ZC))
    d.line(P(BX2, y_front, ZC), P(BX2, y_back, ZC))
    d.spline(arc3(BY1, 0, 135), closed=False, layer="MEC-ISO-FINO")  # seam between cover and housing
    d.line(P(BX2, BY1, PT), P(BX2, BY1, ZC), layer="MEC-ISO-FINO")
    d.on("MEC-ISO")
    # front of the cover: hole D30, shaft D25 coming out 16 mm, two screw heads D10
    E((60, y_front, ZC), "y", 15, layer="MEC-ISO-FINO")
    E((60, -4, ZC), "y", 12.5)
    for sgn_a in (135, 315):
        a = math.radians(sgn_a)
        d.line(P(60 + 12.5 * math.cos(a), -4, ZC + 12.5 * math.sin(a)), P(60 + 12.5 * math.cos(a), y_front, ZC + 12.5 * math.sin(a)))
    for tx, tz in TAPS:
        E((tx, 6, tz), "y", 5)
        E((tx, 6, tz), "y", 2.2, layer="MEC-ISO-FINO")
        for a in (135, 315):
            ar = math.radians(a)
            d.line(P(tx + 5 * math.cos(ar), 6, tz + 5 * math.sin(ar)), P(tx + 5 * math.cos(ar), 12, tz + 5 * math.sin(ar)))
    # axis
    d.on("MEC-EJES")
    d.line(P(60, -14, ZC), P(60, PD + 6, ZC))


# ---------------------------------------------------------------------------------------------
# Assembly sheet: front view, section, iso, balloons, bill of materials
# ---------------------------------------------------------------------------------------------
BOM = [
    ("1", "1", "Carcasa de rodamiento", "Fund. gris EN-GJL-250", "Plano P-100"),
    ("2", "1", "Rodamiento bolas 25x52x15", "Acero cromo", "ISO 15"),
    ("3", "1", "Eje D25 x 68", "Acero C45", "Plano P-103"),
    ("4", "1", "Tapa frontal D72 x 8", "Acero S235", "Plano P-104"),
    ("5", "2", "Tornillo M6 x 16 allen", "Acero 8.8", "ISO 4762"),
    ("6", "4", "Tornillo M8 x 25 allen", "Acero 8.8", "ISO 4762"),
    ("7", "1", "Anillo de retención D25", "Acero muelle", "DIN 471"),
]


def draw_assembly_front(d: Draft, ox: float) -> None:
    F = lambda x, z: front(x, z, ox)
    # outline of the housing, as in the part drawing
    d.on("MEC-CONTORNO")
    d.pline([F(0, 0), F(PW, 0), F(PW, PT), F(BX2 + 4, PT)])
    d.arc(F(BX2 + 4, PT + 4), 4, 180, 270)
    d.pline([F(BX2, PT + 4), F(BX2, ZC)])
    d.arc(F(60, ZC), RO, 0, 180)
    d.pline([F(BX1, ZC), F(BX1, PT + 4)])
    d.arc(F(BX1 - 4, PT + 4), 4, 270, 360)
    d.pline([F(BX1 - 4, PT), F(0, PT), F(0, 0)])
    d.on("MEC-COMP-EJE")
    d.circle(F(60, ZC), 12.5)
    d.circle(F(60, ZC), 11.5, layer="MEC-ISO-FINO")
    d.circle(F(60, ZC), 15, layer="MEC-ROSCA")
    for x, z in TAPS:
        d.circle(F(x, z), 5, layer="MEC-COMP-TORNILLO")
        d.lines([polar(F(x, z), 2.4, 60 * k + 30) for k in range(6)], closed=True, layer="MEC-COMP-TORNILLO")
    for hx, hy in HOLES[:2]:  # bolt heads M8 on the plate
        d.rect(F(hx - 6.5, PT), F(hx + 6.5, PT + 8), layer="MEC-COMP-TORNILLO")
        d.line(F(hx - 2.5, PT + 4), F(hx + 2.5, PT + 4), layer="MEC-ROSCA")
    d.on("MEC-EJES")
    d.line(F(60, -5), F(60, 95))
    d.line(F(-6, ZC), F(PW + 6, ZC))


def build_bom_table(d: Draft, at):
    e = d.e
    d.on("MEC-TEXTO")
    e.x("tablestyle", name="LISTA-PIEZAS", textHeight=2.2, current=True)
    for cs in ("Title", "Header", "Data"):
        e.x("tablestyle.cellstyle", name=cs, textStyle="MEC", align="MC")
    widths = [12, 14, 58, 44, 28]
    res = e.x("table", at=list(at), rows=len(BOM), cols=1, rowHeight=7, colWidth=widths[0], title="LISTA DE PIEZAS",
              header=["POS."], cells=[[r[0]] for r in BOM])
    th = d.handle(res)
    if th:
        for k, w in enumerate(widths[1:], start=1):
            e.x("table.insertcol", handle=th, width=w)
        e.x("table.merge", handle=th, row=0, col=0, rows=1, cols=5)
        heads = ["POS.", "CANT.", "DESCRIPCIÓN", "MATERIAL", "NORMA / PLANO"]
        for c, t in enumerate(heads):
            e.x("table.set", handle=th, row=1, col=c, text=t)
        for r, row in enumerate(BOM):
            for c, t in enumerate(row):
                e.x("table.set", handle=th, row=r + 2, col=c, text=t)
    return th


def draw_assembly(d: Draft) -> None:
    e = d.e
    e.x("dimstyle", name="MEC1", current=True)
    ox = AO
    draw_assembly_front(d, ox)
    # section A-A of the assembly, to the right of the front view
    sax = ox + 215
    draw_section_aa(d, sax, assembly=True)
    # dimensions
    d.on("MEC-COTAS")
    d.dim(front(0, 0, ox), front(PW, 0, ox), (ox + 60, FY0 - 9))
    d.dim((sax - 20, FY0 + ZC + BORE1), (sax - 35, FY0 + ZC + BORE1), (sax - 27, FY0 + ZC + 40))
    d.dim((sax - 70, FY0), (sax, FY0), (sax - 35, FY0 - 9))
    # section marker on the front view
    d.on("MEC-CORTE")
    d.line(front(60, -12, ox), front(60, ZC + RO + 14, ox))
    d.on("MEC-SIMBOLOS")
    for y_end, sy in ((-12, -17), (ZC + RO + 14, ZC + RO + 19)):
        d.line(front(60, y_end, ox), front(66, y_end, ox))
        d.solid([front(66, y_end, ox), front(62, y_end + 1.4, ox), front(62, y_end - 1.4, ox)], layer="MEC-SIMBOLOS")
        d.insert("MARCA-CORTE", front(60, sy, ox), layer="MEC-SIMBOLOS", ID="A")
    d.on("MEC-TEXTO")
    d.text(front(60, ZC + RO + 26, ox), "VISTA FRONTAL", 3.2, "MC", style="MEC-B")
    d.text((sax - 35, FY0 + ZC + RO + 26), "SECCIÓN A-A", 3.2, "MC", style="MEC-B")
    # isometric view
    isox, isoy = ox + 250, 60
    draw_iso(d, isox, isoy)
    d.on("MEC-TEXTO")
    d.text((isox + 76, isoy - 74), "VISTA ISOMÉTRICA", 3.2, "MC", style="MEC-B")
    # balloons with multileaders: leader tip on the part, balloon block as the content
    tips = {
        1: (front(BX1 + 3, 30, ox), (ox - 22, FY0 + 62)),
        2: ((sax - 27.5, FY0 + ZC + 18.75), (sax - 15, FY0 + 118)),
        3: ((sax - 62, FY0 + ZC), (sax - 75, FY0 + 118)),
        4: ((sax - 16, FY0 + ZC + 25), (sax + 20, FY0 + 118)),
        5: (front(91, ZC, ox), (ox + 150, FY0 + 78)),
        6: (front(106, PT + 4, ox), (ox + 145, FY0 + 30)),
        7: ((sax - 36, FY0 + ZC + 13.5), (sax + 50, FY0 + 100)),
    }
    d.on("MEC-GLOBOS")
    for pos, (tip, land) in tips.items():
        e.x("mleader", points=[list(tip), list(land)], leaderType="straight", block=f"GLOBO-{pos}", blockAttach="center")
    d.on("MEC-TEXTO")
    d.mtext((ox - 10, FY0 - 40), "NOTAS\\P1. Apretar tornillos M8 con par 25 N·m.\\P2. Engrasar el rodamiento con grasa de litio.\\P3. Cotas en milímetros.", 2.5, width=150, layer="MEC-TEXTO")
    e.x("dimstyle", name="MEC2", current=True)


# ---------------------------------------------------------------------------------------------
# Layouts
# ---------------------------------------------------------------------------------------------
def viewport(d: Draft, layout: str, p1, p2, center, scale: str):
    d.on("RTL-VIEWPORTS")
    res = d.x("mview", p1=list(p1), p2=list(p2), layout=layout)
    vh = res["viewports"][0] if res else None
    if vh:
        d.x("viewport.set", handle=vh, scale=scale, center=list(center), locked=True)


def new_layout(d: Draft, name: str, paper: str, block: str, attribs: dict):
    e = d.e
    e.x("layout.new", name=name, viewport=False)
    e.x("layout.set", name=name)
    e.x("pagesetup", layout=name, paper=paper, landscape=True, margins=[0, 0, 0, 0], plotStyleTable="monochrome.ctb")
    d.insert(block, (0, 0), layer="RTL-MARCO", **attribs)


def build_layouts(d: Draft) -> list[str]:
    n1 = "A1-01 PIEZA 2a1"
    new_layout(d, n1, "A1", "ROTULO-MEC-A1", dict(
        TITULO="CARCASA DE RODAMIENTO", MATERIAL="EN-GJL-250", TOLERANCIAS="ISO 2768-m", CODIGO="P-100", ESCALA="2:1",
        FECHA="04/11/2026", HOJA="1 / 2", DIBUJADO="E. Ejemplo", REVISADO="R. Muestra", MASA="2,35 kg"))
    viewport(d, n1, (25, 68), (835, 584), (150, 104), "2:1")
    n2 = "A2-02 ENSAMBLAJE 1a1"
    new_layout(d, n2, "A2", "ROTULO-MEC-A2", dict(
        TITULO="CONJUNTO SOPORTE DE EJE", MATERIAL="VARIOS", TOLERANCIAS="ISO 2768-m", CODIGO="E-100", ESCALA="1:1",
        FECHA="04/11/2026", HOJA="2 / 2", DIBUJADO="E. Ejemplo", REVISADO="R. Muestra", MASA="3,10 kg"))
    viewport(d, n2, (25, 62), (574, 410), (AO + 219.5, 100), "1:1")
    build_bom_table(d, (418, 405))
    return [n1, n2]


def main() -> int:
    args = common.parse_args("pieza-ensamblaje")
    e = common.open_engine(args)
    d = Draft(e)
    setup(d)
    define_blocks(d)
    draw_front(d)
    draw_top(d)
    draw_left(d)
    draw_section_aa(d)
    draw_section_bb(d)
    draw_sheet1_annotations(d)
    draw_assembly(d)
    layouts = build_layouts(d)
    common.finish(e, args, "pieza-ensamblaje", layouts)
    e.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
