#!/usr/bin/env python3
"""edificio-residencial.dxf: a two-storey residential building (12 x 20 m), drawn with BidCad.

Model space holds both floor plans (1:50), a building section and the front elevation (1:100).
Three paper-space layouts carry viewports at 1:50 and 1:100 plus an original title block.
Units: millimetres. Room labels and notes are in Spanish; code and comments are in English.
"""
from __future__ import annotations

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "lib"))

import common  # noqa: E402
import rectunion as ru  # noqa: E402
from draft import Draft, fmt_area  # noqa: E402

# ---------------------------------------------------------------------------------------------
# Geometry constants
# ---------------------------------------------------------------------------------------------
AX = {"A": 0, "B": 3600, "C": 6000, "D": 8400, "E": 12000}
AY = {1: 0, 2: 4000, 3: 8000, 4: 12000, 5: 16000, 6: 20000}
W, L = 12000, 20000
EXT, MID, INT = 300, 200, 100
COL = 300
STAIR_Y0, TREAD = 8800, 260  # foot of the stair flights and tread depth
SEC_X = 7000  # the building section A-A cuts the plan along x = 7000 (through stair flight B)
FLOOR_DX = 24000  # the first-floor plan is drawn this far to the right of the ground-floor plan
STOREY = 3000

# text heights at 1:50 (2.5 / 3.5 / 5 / 7 mm on paper)
H_S, H_N, H_L, H_XL = 125, 175, 250, 350
# text heights at 1:100 for the section and the elevation
HS_S, HS_N, HS_L, HS_XL = 250, 350, 500, 700

LAYERS = [
    # name, colour, linetype, lineweight (mm)
    ("EST-EJES", 1, "CENTER", 0.13),
    ("EST-PILARES", 7, None, 0.35),
    ("ARQ-MUROS", 7, None, 0.50),
    ("ARQ-MUROS-RAYADO", 8, None, 0.09),
    ("ARQ-PUERTAS", 30, None, 0.25),
    ("ARQ-VENTANAS", 4, None, 0.25),
    ("ARQ-ESCALERAS", 6, None, 0.18),
    ("ARQ-MOBILIARIO", 9, None, 0.13),
    ("ARQ-SANITARIOS", 150, None, 0.13),
    ("ARQ-COCINA", 34, None, 0.13),
    ("ARQ-OCULTO", 8, "HIDDEN", 0.13),
    ("ARQ-BARANDILLA", 7, None, 0.18),
    ("ANO-COTAS", 3, None, 0.13),
    ("ANO-TEXTO", 7, None, 0.18),
    ("ANO-LOCALES", 2, None, 0.18),
    ("ANO-MARCAS", 4, None, 0.13),
    ("ANO-NIVELES", 4, None, 0.18),
    ("ANO-SIMBOLOS", 7, None, 0.25),
    ("ANO-CORTE", 1, "PHANTOM", 0.35),
    ("SEC-CORTE", 7, None, 0.50),
    ("SEC-RAYADO", 8, None, 0.09),
    ("SEC-VISTA", 9, None, 0.13),
    ("ALZ-FACHADA", 7, None, 0.25),
    ("ALZ-TERRENO", 3, None, 0.35),
    ("ALZ-VIDRIO", 4, None, 0.13),
    ("RTL-MARCO", 7, None, 0.35),
    ("RTL-VIEWPORTS", 8, None, 0.09),
]


SCHEDULE = {  # mark -> (description, width, height)
    "P1": ("Entrada vivienda", 1000, 2100),
    "P2": ("Paso liso", 800, 2100),
    "P3": ("Portal doble", 1800, 2100),
    "V1": ("Corredera salón", 1500, 1200),
    "V2": ("Corredera dormit.", 1400, 1200),
    "V3": ("Alta de baño", 600, 600),
    "V4": ("Ventanal salón", 2400, 1500),
    "V5": ("Cocina", 1200, 1200),
    "V6": ("Descansillo", 1400, 1200),
}


def tw(s: str, h: float) -> float:
    """Rough text width (LiberationSans) used to centre attribute text, which has no justification."""
    w = 0.0
    for c in s:
        if c in "il.,:;'|!":
            w += 0.26
        elif c in "mwMW":
            w += 0.85
        elif c == " ":
            w += 0.28
        elif c.isupper():
            w += 0.69
        elif c.isdigit():
            w += 0.556
        else:
            w += 0.53
    return w * h * 1.4


# ---------------------------------------------------------------------------------------------
# Drawing set-up: styles, layers, blocks
# ---------------------------------------------------------------------------------------------
def setup(d: Draft) -> None:
    e = d.e
    e.x("units", lunits=2, luprec=0, insunits=4)
    e.x("style", name="ARQ", font="LiberationSans-Regular.ttf", current=True)
    e.x("style", name="ARQ-B", font="LiberationSans-Bold.ttf")
    e.x("linetype", names=["CENTER", "HIDDEN", "PHANTOM", "DASHED", "DASHDOT"])
    e.x("ltscale", scale=50)
    e.x(
        "layer.apply",
        create=[dict(name=n, color=c, lineweight=lw, **({"linetype": lt} if lt else {})) for n, c, lt, lw in LAYERS],
        current="ARQ-MUROS",
    )
    d.layer = "ARQ-MUROS"
    # the viewport frames must not plot
    e.x("layer.set", name="RTL-VIEWPORTS", plot=False)
    for name, scale in (("PL50", 50), ("SE100", 100)):
        e.x("dimstyle", name=name, current=False, DIMSCALE=scale, DIMTSZ=1.5, DIMDEC=0, DIMEXO=2.5, DIMEXE=1.5,
            DIMTAD=1, DIMGAP=1.0, DIMTXSTY="ARQ", DIMTXT=2.5, DIMDLE=1.0, DIMLUNIT=2, DIMLFAC=1.0, DIMDLI=7.0)
    e.x("dimstyle", name="PL50", current=True)


def define_blocks(d: Draft) -> None:
    # ---- doors: hinge at the origin, opening along +x, leaf open towards +y
    def door(w: int, leaf_t: int = 40):
        def build():
            d.rect((0, 0), (leaf_t, w))
            d.arc((0, 0), w, 0, 90)
            d.line((0, 0), (w, 0))
        return build

    def door_tags(name: str, w: int):
        d.attdef("TIPO", (0, -400), 50, default="Puerta abatible", invisible=True)
        d.attdef("ANCHO", (0, -450), 50, default=str(w), invisible=True)
        d.attdef("ALTO", (0, -500), 50, default="2100", invisible=True)
        d.attdef("MARCA", (0, -550), 50, default=name, invisible=True)

    for w, mark in ((800, "P2"), (1000, "P1")):
        def build(w=w, mark=mark):
            door(w)()
            door_tags(mark, w)
        d.define_block(f"PUERTA-{w}", (0, 0), build, f"Single swing door {w} mm")

    def double():
        d.rect((0, 0), (40, 900))
        d.arc((0, 0), 900, 0, 90)
        d.rect((1800 - 40, 0), (1800, 900))
        d.arc((1800, 0), 900, 90, 180)
        d.line((0, 0), (1800, 0))
        door_tags("P3", 1800)
    d.define_block("PUERTA-DOBLE-1800", (0, 0), double, "Double swing door 1800 mm")

    # ---- windows: opening along +x from the origin, wall centred on y = 0
    def window(w: int, t: int):
        def build():
            d.rect((0, -t / 2), (w, t / 2))
            d.line((0, -35), (w, -35))
            d.line((0, 35), (w, 35))
            d.line((w / 2, -35), (w / 2, 35))
            d.attdef("TIPO", (0, -400), 50, default="Ventana corredera", invisible=True)
            d.attdef("ANCHO", (0, -450), 50, default=str(w), invisible=True)
            d.attdef("ALTO", (0, -500), 50, default="1200", invisible=True)
            d.attdef("MARCA", (0, -550), 50, default="V", invisible=True)
        return build

    for w in (600, 1200, 1400, 1500, 2400):
        d.define_block(f"VENTANA-{w}", (0, 0), window(w, EXT), f"Window {w} mm in a 300 mm wall")

    # ---- tags
    def tag_circle():
        d.circle((0, 0), 230)
        d.attdef("MARCA", (-tw("P1", H_S) / 2, -H_S * 0.36), H_S, default="P1")
    d.define_block("ETIQ-PUERTA", (0, 0), tag_circle, "Door mark bubble")

    def tag_hex():
        d.lines([(230 * math.cos(math.radians(60 * k)), 230 * math.sin(math.radians(60 * k))) for k in range(6)], closed=True)
        d.attdef("MARCA", (-tw("V1", H_S) / 2, -H_S * 0.36), H_S, default="V1")
    d.define_block("ETIQ-VENTANA", (0, 0), tag_hex, "Window mark hexagon")

    def bubble():
        d.circle((0, 0), 300)
        d.attdef("ID", (-tw("A", H_L) / 2, -H_L * 0.36), H_L, default="A")
    d.define_block("BURBUJA-EJE", (0, 0), bubble, "Structural axis bubble")

    def room_tag():
        d.attdef("NOMBRE", (0, 40), H_N, default="LOCAL")
        d.attdef("SUPERFICIE", (0, -230), H_S, default="0,00 m²")
    d.define_block("ETIQ-LOCAL", (0, 0), room_tag, "Room name and area")

    def level():
        d.lines([(-170, 0), (170, 0), (0, -250)], closed=True)
        d.line((-170, 0), (1100, 0))
        d.attdef("NIVEL", (250, 40), H_S, default="±0,00")
    d.define_block("MARCA-NIVEL", (0, 0), level, "Level mark with elevation")

    def section_marker():
        d.circle((0, 0), 300)
        d.attdef("ID", (-tw("A", H_L) / 2, -H_L * 0.36), H_L, default="A")
    d.define_block("MARCA-CORTE", (0, 0), section_marker, "Section cut bubble")

    # ---- fixtures and furniture (origin lower-left, front towards -y, back towards +y)
    def bed(w: int, ln: int, pillows: int):
        def build():
            d.rect((0, 0), (w, ln))
            d.line((0, ln * 0.62), (w, ln * 0.62))
            d.line((0, ln * 0.62 + 120), (w, ln * 0.62 + 120))
            pw = (w - 100 * (pillows + 1)) / pillows
            for k in range(pillows):
                x0 = 100 + k * (pw + 100)
                d.rect((x0, ln - 480), (x0 + pw, ln - 80), fillet=60)
            d.line((0, ln - 40), (w, ln - 40))
        return build
    d.define_block("CAMA-DOBLE", (0, 0), bed(1500, 2000, 2), "Double bed 1500 x 2000")
    d.define_block("CAMA-INDIVIDUAL", (0, 0), bed(900, 2000, 1), "Single bed 900 x 2000")

    def nightstand():
        d.rect((0, 0), (400, 400))
        d.circle((200, 200), 110)
        d.circle((200, 200), 40)
    d.define_block("MESILLA", (0, 0), nightstand, "Bedside table")

    def wardrobe(ln: int):
        def build():
            d.rect((0, 0), (ln, 600))
            d.line((0, 540), (ln, 540))
            n = max(2, round(ln / 600))
            for i in range(1, n):
                d.line((ln * i / n, 540), (ln * i / n, 600))
            d.line((60, 300), (ln - 60, 300))
            k = 100
            while k < ln - 100:
                d.line((k, 150), (k + 70, 450))
                k += 160
        return build
    for ln in (1500, 1800):
        d.define_block(f"ARMARIO-{ln}", (0, 0), wardrobe(ln), f"Wardrobe {ln} x 600")

    def sofa3():
        d.rect((0, 0), (2100, 900))
        d.rect((0, 650), (2100, 900))
        d.rect((0, 0), (200, 650))
        d.rect((1900, 0), (2100, 650))
        d.line((700, 0), (700, 650))
        d.line((1400, 0), (1400, 650))
    d.define_block("SOFA-3", (0, 0), sofa3, "Three-seat sofa")

    def armchair():
        d.rect((0, 0), (850, 850))
        d.rect((0, 600), (850, 850))
        d.rect((0, 0), (170, 600))
        d.rect((680, 0), (850, 600))
    d.define_block("SILLON", (0, 0), armchair, "Armchair")

    def table(w: int, dp: int):
        def build():
            d.rect((0, 0), (w, dp))
            d.rect((60, 60), (w - 60, dp - 60))
        return build
    d.define_block("MESA-CENTRO", (0, 0), table(1000, 550), "Coffee table")
    d.define_block("ESCRITORIO", (0, 0), table(1200, 600), "Desk")

    def tv():
        d.rect((0, 0), (1600, 400))
        d.rect((300, 120), (1300, 170))
    d.define_block("TV-MUEBLE", (0, 0), tv, "TV unit")

    def chair():
        d.rect((0, 0), (420, 420), fillet=60)
        d.line((30, 380), (390, 380))
    d.define_block("SILLA", (0, 0), chair, "Chair")

    def dining():
        d.rect((0, 0), (1400, 800), fillet=40)
        for x in (150, 830):
            d.insert("SILLA", (x, -300))
            d.insert("SILLA", (x + 420, 800 + 300), rot=180)
    d.define_block("MESA-COMEDOR", (0, -300), dining, "Dining table with four chairs")

    def bench():
        d.rect((0, 0), (1000, 400))
        d.line((0, 300), (1000, 300))
    d.define_block("BANCO", (0, 0), bench, "Bench")

    def mailboxes():
        d.rect((0, 0), (1500, 200))
        for k in range(1, 6):
            d.line((250 * k, 0), (250 * k, 200))
    d.define_block("BUZONES", (0, 0), mailboxes, "Mailbox bank")

    # kitchen
    def fridge():
        d.rect((0, 0), (600, 600))
        d.line((0, 0), (600, 600))
        d.line((0, 600), (600, 0))
    d.define_block("NEVERA", (0, 0), fridge, "Refrigerator 600 x 600")

    def unit(w: int):
        def build():
            d.rect((0, 0), (w, 600))
            d.line((20, 40), (w - 20, 40))
        return build
    d.define_block("MODULO-500", (0, 0), unit(500), "Base unit 500")
    d.define_block("MODULO-600", (0, 0), unit(600), "Base unit 600")

    def hob():
        d.rect((0, 0), (600, 600))
        for cx, cy, r in ((165, 165, 90), (435, 165, 70), (165, 435, 70), (435, 435, 90)):
            d.circle((cx, cy), r)
            d.circle((cx, cy), r * 0.45)
    d.define_block("ENCIMERA", (0, 0), hob, "Four-burner hob 600")

    def sink():
        d.rect((0, 0), (1200, 600))
        d.rect((60, 80), (560, 520), fillet=50)
        d.rect((640, 80), (1140, 520), fillet=50)
        d.circle((300, 300), 30)
        d.circle((890, 300), 30)
    d.define_block("FREGADERO-1200", (0, 0), sink, "Double sink 1200")

    # bathroom
    def wc():
        d.rect((0, 400), (400, 750))
        d.ellipse((200, 230), (0, 280), 0.72)
        d.ellipse((200, 230), (0, 220), 0.62)
    d.define_block("INODORO", (0, 0), wc, "Toilet")

    def basin():
        d.rect((0, 0), (600, 450))
        d.ellipse((300, 220), (230, 0), 0.8)
        d.circle((300, 60), 22)
    d.define_block("LAVABO", (0, 0), basin, "Wash basin")

    def tub():
        d.rect((0, 0), (1700, 750))
        d.rect((70, 70), (1630, 680), fillet=220)
        d.circle((1450, 375), 35)
    d.define_block("BANERA", (0, 0), tub, "Bathtub 1700 x 750")


# ---------------------------------------------------------------------------------------------
# Plan data
# ---------------------------------------------------------------------------------------------
class Wall:
    def __init__(self, o: str, c: float, lo: float, hi: float, t: float, ext: bool = False):
        self.o, self.c, self.lo, self.hi, self.t, self.ext = o, c, lo, hi, t, ext

    def rect(self) -> ru.Rect:
        e = self.t / 2
        if self.o == "h":
            return (self.lo - e, self.c - e, self.hi + e, self.c + e)
        return (self.c - e, self.lo - e, self.c + e, self.hi + e)


class Opening:
    def __init__(self, o, c, a, b, kind, mark, hinge="a", swing=1, block=None):
        self.o, self.c, self.a, self.b, self.kind, self.mark = o, c, a, b, kind, mark
        self.hinge, self.swing, self.block = hinge, swing, block

    def mirrored(self) -> "Opening":
        """Mirror about the horizontal centre line of the building (the north flat is a mirror of the south flat)."""
        if self.o == "h":
            return Opening("h", L - self.c, self.a, self.b, self.kind, self.mark, self.hinge, -self.swing, self.block)
        h = {"a": "b", "b": "a"}[self.hinge]
        return Opening("v", self.c, L - self.b, L - self.a, self.kind, self.mark, h, self.swing, self.block)


def south_flat_openings() -> list[Opening]:
    O = Opening
    return [
        O("h", 0, 1800, 4200, "win", "V4", block="VENTANA-2400"),
        O("v", 0, 1750, 3250, "win", "V1", block="VENTANA-1500"),
        O("v", 0, 6150, 7350, "win", "V5", block="VENTANA-1200"),
        O("h", 0, 6900, 7500, "win", "V3", block="VENTANA-600"),
        O("h", 0, 9400, 10800, "win", "V2", block="VENTANA-1400"),
        O("v", W, 1300, 2700, "win", "V2", block="VENTANA-1400"),
        O("v", W, 5300, 6700, "win", "V2", block="VENTANA-1400"),
        O("h", 8000, 4300, 5300, "door", "P1", "a", -1, "PUERTA-1000"),
        O("v", 6000, 6350, 7150, "door", "P2", "a", +1, "PUERTA-800"),
        O("h", 2800, 6700, 7500, "door", "P2", "a", -1, "PUERTA-800"),
        O("v", 8400, 3000, 3800, "door", "P2", "a", +1, "PUERTA-800"),
        O("v", 8400, 4900, 5700, "door", "P2", "b", +1, "PUERTA-800"),
        O("h", 5000, 1200, 3000, "gap", ""),
        O("h", 5000, 4400, 5400, "gap", ""),
    ]


def south_flat_walls() -> list[Wall]:
    return [
        Wall("v", 6000, 0, 8000, INT),
        Wall("v", 8400, 0, 8000, INT),
        Wall("h", 5000, 0, 6000, INT),
        Wall("v", 3600, 5000, 8000, INT),
        Wall("h", 2800, 6000, 8400, INT),
        Wall("h", 4000, 8400, 12000, INT),
    ]


def mirror_wall(w: Wall) -> Wall:
    if w.o == "h":
        return Wall("h", L - w.c, w.lo, w.hi, w.t)
    return Wall("v", w.c, L - w.hi, L - w.lo, w.t)


def floor_data(floor: int):
    walls = [
        Wall("h", 0, 0, W, EXT, True), Wall("h", L, 0, W, EXT, True),
        Wall("v", 0, 0, L, EXT, True),
        Wall("h", 8000, 0, W, MID), Wall("h", 12000, 0, W, MID),
        Wall("v", 8400, 8000, 12000, MID),
    ]
    if floor == 0:
        walls.append(Wall("v", W, 0, L, EXT, True))
    else:  # first floor: open terrace on the east side of the middle band
        walls += [Wall("v", W, 0, 8000, EXT, True), Wall("v", W, 12000, L, EXT, True)]
    sw = south_flat_walls()
    walls += sw + [mirror_wall(w) for w in sw]
    so = south_flat_openings()
    ops = so + [o.mirrored() for o in so]
    O = Opening
    if floor == 0:
        ops += [O("v", 0, 9100, 10900, "door", "P3", "a", +1, "PUERTA-DOBLE-1800"),
                O("v", W, 9600, 10400, "door", "P2", "a", -1, "PUERTA-800")]
    else:
        ops += [O("v", 0, 9300, 10700, "win", "V6", block="VENTANA-1400"),
                O("v", 8400, 9600, 10400, "door", "P2", "a", -1, "PUERTA-800")]
    return walls, ops


def rooms(floor: int):
    """name, interior rectangle (x1, y1, x2, y2), label centre."""
    S = [
        ("SALÓN-COMEDOR", (150, 150, 5950, 4950), (1500, 4300)),
        ("COCINA", (150, 5050, 3550, 7950), (2300, 6350)),
        ("RECIBIDOR", (3650, 5050, 5950, 7950), (4900, 6000)),
        ("PASILLO", (6050, 2850, 8350, 7950), (7200, 4000)),
        ("BAÑO", (6050, 150, 8350, 2750), (7000, 1000)),
        ("DORMITORIO 1", (8450, 150, 11850, 3950), (10000, 900)),
        ("DORMITORIO 2", (8450, 4050, 11850, 7950), (10100, 5300)),
    ]
    out = []
    for name, r, c in S:
        out.append((name, r, c))
    for name, r, c in S:
        nm = name
        out.append((nm, (r[0], L - r[3], r[2], L - r[1]), (c[0], L - c[1])))
    mid = [
        ("VESTÍBULO" if floor == 0 else "DESCANSILLO", (150, 8100, 5950, 11900), (3000, 11000)),
        ("ESCALERA", (6050, 8100, 8350, 11900), (7200, 11250)),
        ("CUARTO CONTADORES" if floor == 0 else "TERRAZA", (8450, 8100, 11850, 11900), (10200, 9300)),
    ]
    out += mid
    return out


def furniture_south() -> list[tuple]:
    """(block, layer, x0, y0, w, d, facing): world footprint lower-left plus the block's w x d and facing."""
    M, K, S = "ARQ-MOBILIARIO", "ARQ-COCINA", "ARQ-SANITARIOS"
    return [
        ("TV-MUEBLE", M, 5550, 1600, 1600, 400, "W"),
        ("SOFA-3", M, 1500, 1350, 2100, 900, "E"),
        ("SILLON", M, 2600, 150, 850, 850, "N"),
        ("MESA-CENTRO", M, 2900, 1900, 1000, 550, "E"),
        ("MESA-COMEDOR", M, 3700, 3350, 1400, 800, "S"),
        ("NEVERA", K, 150, 5050, 600, 600, "E"),
        ("MODULO-500", K, 150, 5650, 500, 600, "E"),
        ("FREGADERO-1200", K, 150, 6150, 1200, 600, "E"),
        ("MODULO-600", K, 150, 7350, 600, 600, "E"),
        ("ENCIMERA", K, 750, 7350, 600, 600, "S"),
        ("MODULO-600", K, 1350, 7350, 600, 600, "S"),
        ("MODULO-600", K, 1950, 7350, 600, 600, "S"),
        ("MODULO-600", K, 2550, 7350, 600, 600, "S"),
        ("BANCO", M, 3650, 5300, 1000, 400, "E"),
        ("BANERA", S, 7600, 150, 1700, 750, "W"),
        ("INODORO", S, 6050, 1100, 400, 750, "E"),
        ("LAVABO", S, 6050, 300, 600, 450, "E"),
        ("CAMA-DOBLE", M, 9600, 1950, 1500, 2000, "S"),
        ("MESILLA", M, 9150, 3550, 400, 400, "S"),
        ("MESILLA", M, 11150, 3550, 400, 400, "S"),
        ("ARMARIO-1800", M, 8450, 150, 1800, 600, "E"),
        ("CAMA-INDIVIDUAL", M, 9150, 5950, 900, 2000, "S"),
        ("CAMA-INDIVIDUAL", M, 10650, 5950, 900, 2000, "S"),
        ("MESILLA", M, 10200, 7550, 400, 400, "S"),
        ("ARMARIO-1500", M, 8450, 6200, 1500, 600, "E"),
        ("ESCRITORIO", M, 9500, 4100, 1200, 600, "N"),
    ]


FACING = {"S": 0, "E": 90, "N": 180, "W": 270}


def place_args(x0, y0, w, dp, facing):
    if facing == "S":
        return (x0, y0), 0
    if facing == "E":
        return (x0 + dp, y0), 90
    if facing == "N":
        return (x0 + w, y0 + dp), 180
    return (x0, y0 + w), 270


# ---------------------------------------------------------------------------------------------
# Floor plan
# ---------------------------------------------------------------------------------------------
def draw_plan(d: Draft, floor: int, ox: float) -> None:
    T = lambda x, y: (x + ox, y)
    walls, ops = floor_data(floor)
    tmap = {(w.o, w.c): w.t for w in walls}
    ext_t = EXT

    # ---- structural grid (axes, bubbles)
    d.on("EST-EJES")
    for k, x in AX.items():  # axes are drawn outside the building only
        d.line(T(x, -3700), T(x, -500))
        d.line(T(x, L + 500), T(x, L + 3700))
    for n, y in AY.items():
        d.line(T(-3700, y), T(-500, y))
        d.line(T(W + 500, y), T(W + 3700, y))
    for k, x in AX.items():
        for y in (-4000, L + 4000):
            d.insert("BURBUJA-EJE", T(x, y), layer="ANO-MARCAS", ID=k)
    for n, y in AY.items():
        for x in (-4000, W + 4000):
            d.insert("BURBUJA-EJE", T(x, y), layer="ANO-MARCAS", ID=str(n))

    # ---- walls: union of the wall rectangles minus the openings, as clean closed outlines
    rects: list[ru.Rect] = []
    for w in walls:
        r = w.rect()
        mine = []
        for op in ops:
            if op.o == w.o and abs(op.c - w.c) < 1 and op.a >= w.lo - 1 and op.b <= w.hi + 1:
                t = w.t
                mine.append((op.a, w.c - t, op.b, w.c + t) if w.o == "h" else (w.c - t, op.a, w.c + t, op.b))
        rects += ru.subtract_openings([r], mine)
    # an opening rectangle spans both faces; for 'v' walls swap the axes
    loops = ru.union_loops(rects)
    d.on("ARQ-MUROS")
    handles = []
    for lp in loops:
        h = d.handle(d.pline([T(*p) for p in lp], closed=True))
        handles.append(h)
    d.on("ARQ-MUROS-RAYADO")
    d.hatch(handles=[h for h in handles if h], pattern="ANSI31", scale=22)

    # ---- columns
    for x in AX.values():
        for y in AY.values():
            d.on("EST-PILARES")
            h = d.handle(d.rect(T(x - COL / 2, y - COL / 2), T(x + COL / 2, y + COL / 2)))
            if h:
                d.on("EST-PILARES")
                d.hatch(handles=[h], pattern="SOLID")

    # ---- door and window blocks, mark tags
    for op in ops:
        if op.kind == "gap":
            continue
        t = tmap.get((op.o, op.c), ext_t)
        if op.kind == "win":
            at = (op.a, op.c) if op.o == "h" else (op.c, op.a)
            d.insert(op.block, T(*at), rot=0 if op.o == "h" else 90, layer="ARQ-VENTANAS", MARCA=op.mark,
                     ANCHO=str(op.b - op.a), ALTO=str(SCHEDULE[op.mark][2]), TIPO=SCHEDULE[op.mark][0])
            mid = (op.a + op.b) / 2
            off = (t / 2 + 650)
            if op.o == "h":
                tp = (mid, op.c - off if op.c < L / 2 else op.c + off)
            else:
                tp = (op.c - off if op.c < W / 2 else op.c + off, mid)
            if op.c in (0, W, L):
                d.insert("ETIQ-VENTANA", T(*tp), layer="ANO-MARCAS", MARCA=op.mark)
        else:
            w = op.b - op.a
            hinge_pos = op.a if op.hinge == "a" else op.b
            if op.o == "h":
                at = (hinge_pos, op.c)
                rot = 0
                sx = 1 if op.hinge == "a" else -1
                sy = 1 if op.swing > 0 else -1
            else:
                at = (op.c, hinge_pos)
                rot = 90
                sx = 1 if op.hinge == "a" else -1
                sy = -1 if op.swing > 0 else 1
            if op.block == "PUERTA-DOBLE-1800":
                at = (op.c, op.a)
                sx, sy = 1, -1
                if op.swing < 0:
                    sy = 1
            d.insert(op.block, T(*at), rot=rot, scale=[sx, sy], layer="ARQ-PUERTAS", MARCA=op.mark, ANCHO=str(w),
                     ALTO=str(SCHEDULE[op.mark][2]), TIPO=SCHEDULE[op.mark][0])
            mid = (op.a + op.b) / 2
            off = -op.swing * (t / 2 + 520)
            tp = (mid, op.c + off) if op.o == "h" else (op.c + off, mid)
            d.insert("ETIQ-PUERTA", T(*tp), layer="ANO-MARCAS", MARCA=op.mark)

    # ---- terrace railing on the first floor
    if floor == 1:
        d.on("ARQ-BARANDILLA")
        d.rect(T(8400 + 100, 8000 + 100), T(W + 150, 12000 - 100))
        d.line(T(W - 80, 8100), T(W - 80, 11900))

    # ---- stair: U-shaped, flight A (east, up from the ground floor) and flight B (west, arrives at +3,00)
    d.on("ARQ-ESCALERAS")
    flights = {"B": (6100, 7150), "A": (7250, 8300)}
    y0, ytop = STAIR_Y0, STAIR_Y0 + 8 * TREAD
    for name, (fx1, fx2) in flights.items():
        lay = "ARQ-OCULTO" if (floor == 1 and name == "A") else "ARQ-ESCALERAS"
        d.line(T(fx1, y0), T(fx1, ytop), layer=lay)
        d.line(T(fx2, y0), T(fx2, ytop), layer=lay)
        for k in range(9):
            d.line(T(fx1, y0 + TREAD * k), T(fx2, y0 + TREAD * k), layer=lay)
    d.pline([T(6100, ytop), T(6100, 11900), T(8300, 11900), T(8300, ytop)], layer="ARQ-ESCALERAS")
    d.line(T(6100, ytop), T(8300, ytop))
    # direction arrow
    ax = 7775 if floor == 0 else 6625
    ay0, ay1 = 8950, 10700
    d.line(T(ax, ay0), T(ax, ay1))
    d.solid([T(ax, ay1), T(ax - 90, ay1 - 280), T(ax + 90, ay1 - 280)], layer="ARQ-ESCALERAS")
    d.on("ANO-TEXTO")
    d.text(T(ax + 230, (ay0 + ay1) / 2), "SUBE" if floor == 0 else "BAJA", H_S, "MC", rot=90)

    # ---- furniture
    for name, lay, x0, y0, w, dp, f in furniture_south():
        at, rot = place_args(x0, y0, w, dp, f)
        d.insert(name, T(*at), rot=rot, layer=lay)
        mat, mrot = (at[0], L - at[1]), -rot
        d.insert(name, T(*mat), rot=mrot, scale=[1, -1], layer=lay)
    if floor == 0:
        d.insert("BUZONES", T(800, 8100), layer="ARQ-MOBILIARIO")
    d.insert("BANCO", T(3200, 11500), layer="ARQ-MOBILIARIO")
    d.insert("BANCO", T(3200, 8350), layer="ARQ-MOBILIARIO")
    if floor == 0:  # electricity meters
        d.on("ARQ-MOBILIARIO")
        for k in range(4):
            d.rect(T(8600 + k * 700, 11500), T(8600 + k * 700 + 600, 11800))

    # ---- room tags
    for name, r, c in rooms(floor):
        area = (r[2] - r[0]) * (r[3] - r[1]) / 1e6
        txt = fmt_area(area)
        wmax = max(tw(name, H_N), tw(txt, H_S))
        d.insert("ETIQ-LOCAL", T(c[0] - wmax / 2, c[1]), layer="ANO-LOCALES", NOMBRE=name, SUPERFICIE=txt)

    # ---- dimensions
    d.on("ANO-COTAS")
    xs = [-ext_t / 2, 1800, 4200, 6900, 7500, 9400, 10800, W + ext_t / 2]
    d.chain([T(x, 0) for x in xs], "x", -1250)
    d.chain([T(x, 0) for x in [0, 3600, 6000, 8400, 12000]], "x", -2150)
    d.chain([T(-ext_t / 2, 0), T(W + ext_t / 2, 0)], "x", -3050)
    ys = sorted({-ext_t / 2, 1750, 3250, 6150, 7350, 9100 if floor == 0 else 9300, 10900 if floor == 0 else 10700,
                 L - 7350, L - 6150, L - 3250, L - 1750, L + ext_t / 2})
    d.chain([T(0, y) for y in ys], "y", ox - 1250)
    d.chain([T(0, y) for y in AY.values()], "y", ox - 2150)
    d.chain([T(0, -ext_t / 2), T(0, L + ext_t / 2)], "y", ox - 3050)
    d.chain([T(W, y) for y in AY.values()], "y", ox + W + 1500)
    d.chain([T(W, -ext_t / 2), T(W, L + ext_t / 2)], "y", ox + W + 2400)
    # interior clear dimensions
    for a, b, at in (
        ((6050, 4600), (8350, 4600), (7200, 4450)),
        ((150, 10300), (5950, 10300), (3050, 10150)),
    ):
        d.dim(T(*a), T(*b), T(*at))
    d.dim(T(2000, 8100), T(2000, 11900), T(1850, 10000), rotation=90)

    # ---- level mark, titles
    lvl = "±0,00" if floor == 0 else "+3,00"
    d.insert("MARCA-NIVEL", T(2500, 8700), layer="ANO-NIVELES", NIVEL=lvl)

    d.on("ANO-TEXTO")
    title = "PLANTA BAJA" if floor == 0 else "PLANTA PRIMERA"
    d.text(T(W / 2, -6400), title, H_XL, "MC", style="ARQ-B")
    d.text(T(W / 2, -7000), "ESCALA 1:50", H_N, "MC")
    d.line(T(W / 2 - 2200, -6750), T(W / 2 + 2200, -6750), layer="ANO-SIMBOLOS")

    # ---- section cut A-A: a vertical cut through stair flight B, looking east
    d.on("ANO-CORTE")
    d.line(T(SEC_X, -4300), T(SEC_X, L + 4300))
    d.on("ANO-SIMBOLOS")
    for y_end, by in ((-4300, -4900), (L + 4300, L + 4900)):
        d.line(T(SEC_X, y_end), T(SEC_X + 800, y_end))
        d.solid([T(SEC_X + 800, y_end), T(SEC_X + 450, y_end + 130), T(SEC_X + 450, y_end - 130)], layer="ANO-SIMBOLOS")
        d.insert("MARCA-CORTE", T(SEC_X, by), layer="ANO-SIMBOLOS", ID="A")

    # ---- north arrow (ground-floor plan only)
    if floor == 0:
        c = (15500, -5500)
        d.on("ANO-SIMBOLOS")
        d.circle(T(*c), 900)
        d.solid([T(c[0], c[1] + 1500), T(c[0] - 380, c[1] - 700), T(c[0], c[1] - 300)], layer="ANO-SIMBOLOS")
        d.pline([T(c[0], c[1] - 300), T(c[0] + 380, c[1] - 700), T(c[0], c[1] + 1500)], closed=False)
        d.text(T(c[0], c[1] + 1850), "N", H_XL, "MC", style="ARQ-B")


# ---------------------------------------------------------------------------------------------
# Section A-A and front elevation (1:100 text sizes)
# ---------------------------------------------------------------------------------------------
SZ0 = -26000  # model y of the +-0,00 level for the section and the elevation
SEC_OX = FLOOR_DX  # the section starts at this x
ZSLAB1, ZSLAB2 = 2750, 5750  # undersides of the first-floor and roof slabs (slabs are 250 thick)
RISER = 1500 / 9


def sp(y: float, z: float):
    """Section A-A: plan y (north on the left, looking east) and level z to model coordinates."""
    return (SEC_OX + (L - y), SZ0 + z)


def ep(x: float, z: float):
    return (x, SZ0 + z)


def cut_region(d: Draft, rects, to_pt, solid: bool):
    """Section poche of rectangles (a1, z1, a2, z2): merged outlines plus a fill (solid = concrete, lines = masonry)."""
    loops = ru.union_loops(rects)
    d.on("SEC-CORTE")
    hs = [d.handle(d.pline([to_pt(*p) for p in lp], closed=True)) for lp in loops]
    d.on("SEC-RAYADO")
    hs = [h for h in hs if h]
    if solid:
        d.hatch(handles=hs, pattern="SOLID")
    else:
        d.hatch(handles=hs, pattern="ANSI31", scale=38)


def draw_section(d: Draft) -> None:
    e = d.e
    e.x("dimstyle", name="SE100", current=True)
    C: list[ru.Rect] = []  # concrete: slabs, footings, foundation walls, parapets, landing
    M: list[ru.Rect] = []  # masonry walls
    C.append((-150, -150, L + 150, 0))  # slab on grade
    for yc, t in ((0, 300), (L, 300)):  # strip footings and foundation walls of the exterior walls
        C.append((yc - 550, -1550, yc + 550, -1150))
        C.append((yc - t / 2, -1150, yc + t / 2, -150))
    for yc in (8000, 12000):
        C.append((yc - 400, -1350, yc + 400, -1050))
        C.append((yc - 100, -1050, yc + 100, -150))
    # exterior walls with the high bathroom window (z 1500-2100) on both floors
    for a, b in ((-150, 150), (L - 150, L + 150)):
        for z1, z2 in ((0, 1500), (2100, 2750), (3000, 4500), (5100, 5750)):
            M.append((a, z1, b, z2))
    C.append((-100, 6000, 100, 6900))  # parapets
    C.append((L - 100, 6000, L + 100, 6900))
    for yc in (8000, 12000):  # walls of the stair core
        M.append((yc - 100, 0, yc + 100, ZSLAB1))
        M.append((yc - 100, 3000, yc + 100, ZSLAB2))
    for yc in (2800, L - 2800):  # bathroom partitions: lintel zone above the door in the cut plane
        M.append((yc - 50, 2100, yc + 50, ZSLAB1))
        M.append((yc - 50, 5100, yc + 50, ZSLAB2))
    C.append((-150, ZSLAB1, STAIR_Y0 - 700, 3000))  # first-floor slab, south part
    C.append((11900, ZSLAB1, L + 150, 3000))  # first-floor slab, north part
    C.append((10880, 1350, 12000, 1500))  # intermediate stair landing
    C.append((-150, ZSLAB2, L + 150, 6000))  # roof slab
    cut_region(d, C, sp, solid=True)
    cut_region(d, M, sp, solid=False)

    # stair flight B cut by the plane: stepped top, straight soffit
    y0 = STAIR_Y0
    top = [(y0 - 700, 3000), (y0, 3000)]
    for k in range(9):
        yk = y0 + TREAD * k
        zt = 3000 - RISER * k
        top.append((yk, zt - RISER))
        top.append((yk + TREAD, zt - RISER) if k < 8 else (yk, zt - RISER))
    poly = top[:-1] + [(11900, 1500), (11900, 1350), (10741, 1350), (y0, ZSLAB1), (y0 - 700, ZSLAB1)]
    d.on("SEC-CORTE")
    h = d.handle(d.pline([sp(*p) for p in poly], closed=True))
    d.on("SEC-RAYADO")
    d.hatch(handles=[h], pattern="SOLID")

    # visible stair flight A beyond the cut plane and the east walls of the flats
    d.on("SEC-VISTA")
    fa = [(y0, 0)]
    for k in range(9):
        yk = y0 + TREAD * k
        fa += [(yk, RISER * (k + 1)), (yk + TREAD, RISER * (k + 1))]
    d.pline([sp(*p) for p in fa[:-1]] + [sp(11900, 1500)])
    d.line(sp(8869, 0), sp(10741, 1350))
    for yc in (4000, L - 4000):  # columns on axis D beyond the cut
        d.rect(sp(yc - 150, 0), sp(yc + 150, ZSLAB1))
        d.rect(sp(yc - 150, 3000), sp(yc + 150, ZSLAB2))
    for ya, yb in ((3000, 3800), (4900, 5700)):  # door leaves in the east partition of the corridor
        for z0 in (0, 3000):
            d.rect(sp(ya, z0), sp(yb, z0 + 2100))
            d.rect(sp(L - yb, z0), sp(L - ya, z0 + 2100))
    d.rect(sp(9600, 3000), sp(10400, 5100))  # terrace door beyond the stair
    # glazing of the bathroom windows and doors in the cut plane
    d.on("ALZ-VIDRIO")
    for yc in (0, L):
        for z0 in (1500, 4500):
            d.rect(sp(yc - 150, z0), sp(yc + 150, z0 + 600))
            d.line(sp(yc - 25, z0), sp(yc - 25, z0 + 600))
            d.line(sp(yc + 25, z0), sp(yc + 25, z0 + 600))
    d.on("SEC-VISTA")
    for yc in (2800, L - 2800):  # door leaves in the bathroom partitions
        for z0 in (0, 3000):
            d.rect(sp(yc - 20, z0), sp(yc + 20, z0 + 2100))
    # terrain
    d.on("ALZ-TERRENO")
    d.line(sp(-3500, -150), sp(-150, -150))
    d.line(sp(L + 150, -150), sp(L + 3500, -150))
    d.line(sp(-3500, -150), sp(-3500, -400))
    d.line(sp(L + 3500, -150), sp(L + 3500, -400))
    # level marks and labels
    for z, v in ((0, "±0,00"), (3000, "+3,00"), (6000, "+6,00"), (6900, "+6,90")):
        d.insert("MARCA-NIVEL", sp(L + 3600 + 1200, z), rot=0, scale=2, layer="ANO-NIVELES", NIVEL=v)
    d.on("ANO-TEXTO")
    for name, yc, z in (("BAÑO", 1450, 800), ("PASILLO", 5400, 800), ("CAJA DE ESCALERA", 10000, 5350), ("PASILLO", L - 5400, 800), ("BAÑO", L - 1450, 800),
                        ("BAÑO", 1450, 3800), ("PASILLO", 5400, 3800), ("PASILLO", L - 5400, 3800), ("BAÑO", L - 1450, 3800)):
        d.text(sp(yc, z), name, HS_S, "MC")
    # dimensions: axes and overall below the ground line, levels at the south end
    d.on("ANO-COTAS")
    pts = [sp(y, 0) for y in sorted(AY.values(), reverse=True)]
    d.chain([(p[0], SZ0 - 0) for p in pts], "x", SZ0 - 2600)
    d.chain([sp(L + 150, 0), sp(-150, 0)], "x", SZ0 - 3500)
    xlev = SEC_OX + L + 1100
    d.chain([(xlev, SZ0 + z) for z in (0, 3000, 6000, 6900)], "y", xlev + 1100)
    d.chain([(xlev, SZ0), (xlev, SZ0 + 6900)], "y", xlev + 2100)
    # stair note
    d.on("ANO-TEXTO")
    d.text(sp(L / 2, -5700), "SECCIÓN A-A", HS_XL, "MC", style="ARQ-B")
    d.text(sp(L / 2, -6700), "ESCALA 1:100", HS_N, "MC")
    d.line(sp(L / 2 - 2800, -6200), sp(L / 2 + 2800, -6200), layer="ANO-SIMBOLOS")
    e.x("dimstyle", name="PL50", current=True)


def draw_elevation(d: Draft) -> None:
    e = d.e
    e.x("dimstyle", name="SE100", current=True)
    d.on("ALZ-FACHADA")
    outer = d.handle(d.pline([ep(-150, -150), ep(12150, -150), ep(12150, 6900), ep(-150, 6900)], closed=True))
    # openings of the south facade: x range, sill, height, panes
    OP = [(1800, 4200, 900, 1500, 3), (6900, 7500, 1500, 600, 1), (9400, 10800, 900, 1200, 2)]
    d.on("ALZ-VIDRIO")
    holes = []
    for floor in (0, 1):
        for xa, xb, sill, h, panes in OP:
            z0 = sill + floor * 3000
            holes.append(d.handle(d.rect(ep(xa, z0), ep(xb, z0 + h))))
            for k in range(1, panes):
                d.line(ep(xa + (xb - xa) * k / panes, z0), ep(xa + (xb - xa) * k / panes, z0 + h))
            d.line(ep(xa - 60, z0 - 40), ep(xb + 60, z0 - 40), layer="ALZ-FACHADA")
            d.on("ALZ-VIDRIO")
    d.on("SEC-RAYADO")
    d.hatch(handles=[outer] + [h for h in holes if h], pattern="BRICK", scale=70)
    d.on("ALZ-FACHADA")
    for z in (3000, 6000, 6850):
        d.line(ep(-150, z), ep(12150, z))
    d.line(ep(-150, 2750), ep(12150, 2750))
    for x in (0, 3600, 6000, 8400, 12000):  # structural axes marked as thin lines
        d.line(ep(x, -150), ep(x, 6900), layer="EST-EJES")
    # terrain
    d.on("ALZ-TERRENO")
    d.line(ep(-3500, -150), ep(15500, -150))
    d.rect(ep(-3500, -900), ep(15500, -150))
    d.hatch(points=[ep(-3000, -500)], pattern="EARTH", scale=110, layer="SEC-RAYADO")
    # level marks, dimensions, title
    for z, v in ((0, "±0,00"), (3000, "+3,00"), (6000, "+6,00"), (6900, "+6,90")):
        d.insert("MARCA-NIVEL", ep(-3200, z), scale=2, layer="ANO-NIVELES", NIVEL=v)
    d.on("ANO-COTAS")
    xs = [-150, 1800, 4200, 6900, 7500, 9400, 10800, 12150]
    d.chain([ep(x, 0) for x in xs], "x", SZ0 - 1700)
    d.chain([ep(x, 0) for x in (0, 3600, 6000, 8400, 12000)], "x", SZ0 - 2600)
    d.chain([ep(-150, 0), ep(12150, 0)], "x", SZ0 - 3500)
    xlev = 12150 + 1000
    d.chain([(xlev, SZ0 + z) for z in (0, 3000, 6000, 6900)], "y", xlev + 1100)
    d.chain([(xlev, SZ0), (xlev, SZ0 + 6900)], "y", xlev + 2100)
    for x in (0, 3600, 6000, 8400, 12000):
        d.insert("BURBUJA-EJE", ep(x, 7700), scale=1.5, layer="ANO-MARCAS", ID={0: "A", 3600: "B", 6000: "C", 8400: "D", 12000: "E"}[x])
    d.on("ANO-TEXTO")
    d.text(ep(6000, -5700), "ALZADO PRINCIPAL (SUR)", HS_XL, "MC", style="ARQ-B")
    d.text(ep(6000, -6700), "ESCALA 1:100", HS_N, "MC")
    d.line(ep(3000, -6200), ep(9000, -6200), layer="ANO-SIMBOLOS")
    e.x("dimstyle", name="PL50", current=True)


# ---------------------------------------------------------------------------------------------
# Paper space: title block, layouts, viewports
# ---------------------------------------------------------------------------------------------
def define_title_block(d: Draft, name: str, w: int, h: int, strip: int) -> None:
    """Original title block for a sheet w x h mm: frame, a strip of fields along the bottom, attributes."""
    def build():
        d.rect((20, 10), (w - 10, h - 10))
        top = 10 + strip
        d.line((20, top), (w - 10, top))
        right = w - 10
        # emblem: a roof and a base line inside a square
        d.rect((20, 10), (20 + strip, top))
        d.lines([(20 + strip * 0.2, 10 + strip * 0.45), (20 + strip * 0.5, 10 + strip * 0.8), (20 + strip * 0.8, 10 + strip * 0.45)], closed=True)
        d.rect((20 + strip * 0.3, 10 + strip * 0.2), (20 + strip * 0.7, 10 + strip * 0.45))
        x1 = 20 + strip
        d.line((x1 + 150, 10), (x1 + 150, top))
        d.text((x1 + 5, top - 8), "ESTUDIO", 2.0)
        d.text((x1 + 5, top - 18), "ARQUITECTURA EJEMPLO", 4.0, style="ARQ-B")
        d.text((x1 + 5, top - 28), "Calle de Muestra 12 · 00000 Ciudad", 2.5)
        d.text((x1 + 5, top - 36), "estudio@ejemplo.invalid", 2.5)
        # project block
        px1 = x1 + 150
        d.line((px1 + 330, 10), (px1 + 330, top))
        d.text((px1 + 5, top - 7), "PROYECTO", 2.0)
        d.attdef("PROYECTO", (px1 + 5, top - 20), 7.0, default="PROYECTO")
        d.text((px1 + 5, top - 30), "CONTENIDO DE LA HOJA", 2.0)
        d.attdef("TITULO", (px1 + 5, top - 41), 5.0, default="TITULO")
        # right fields: 3 columns x 2 rows
        fx = px1 + 330
        cw = (right - fx) / 3
        mid = 10 + strip / 2
        d.line((fx, mid), (right, mid))
        for k in (1, 2):
            d.line((fx + cw * k, 10), (fx + cw * k, top))
        labels = [("ESCALA", "ESCALA", 0, 1), ("FECHA", "FECHA", 1, 1), ("HOJA", "HOJA", 2, 1),
                  ("DIBUJADO", "DIBUJADO", 0, 0), ("REVISADO", "REVISADO", 1, 0), ("UNIDADES", "UNIDADES", 2, 0)]
        for tag, lab, col, row in labels:
            x0 = fx + cw * col + 3
            y0 = mid + (strip / 2 if row else 0)
            d.text((x0, y0 - 6), lab, 1.8)
            d.attdef(tag, (x0, y0 - 16), 4.5 if row else 3.5, default=lab)
    d.define_block(name, (0, 0), build, f"Original title block for a {w} x {h} mm sheet")


def new_layout(d: Draft, name: str, paper: str, w: int, h: int, strip: int, block: str, attribs: dict) -> None:
    e = d.e
    e.x("layout.new", name=name, viewport=False)
    e.x("layout.set", name=name)
    e.x("pagesetup", layout=name, paper=paper, landscape=True, margins=[0, 0, 0, 0], plotStyleTable="monochrome.ctb")
    d.insert(block, (0, 0), layer="RTL-MARCO", **attribs)


def viewport(d: Draft, layout: str, p1, p2, center, scale: str) -> None:
    d.on("RTL-VIEWPORTS")
    res = d.x("mview", p1=list(p1), p2=list(p2), layout=layout)
    vh = res["viewports"][0] if res else None
    if vh:
        d.x("viewport.set", handle=vh, scale=scale, center=list(center), locked=True)


def schedule_counts() -> dict[str, int]:
    counts: dict[str, int] = {}
    for fl in (0, 1):
        _, ops = floor_data(fl)
        for o in ops:
            if o.kind != "gap":
                counts[o.mark] = counts.get(o.mark, 0) + 1
    return counts


def build_layouts(d: Draft) -> list[str]:
    e = d.e
    counts = schedule_counts()
    define_title_block(d, "ROTULO-A0", 1189, 841, 80)
    define_title_block(d, "ROTULO-A1", 841, 594, 70)
    names = []

    # ---------------- A0-01: both floor plans at 1:50, notes and the door/window schedule
    n1 = "A0-01 PLANTAS"
    new_layout(d, n1, "A0", 1189, 841, 80, "ROTULO-A0", dict(
        PROYECTO="EDIFICIO RESIDENCIAL CALLE DEL EJEMPLO", TITULO="PLANTA BAJA Y PLANTA PRIMERA", ESCALA="1:50",
        FECHA="04/11/2026", HOJA="A-01 / 02", DIBUJADO="E. Ejemplo", REVISADO="R. Muestra", UNIDADES="mm"))
    cy = 9000
    viewport(d, n1, (30, 100), (480, 780), (6250, cy), "1:50")
    viewport(d, n1, (495, 100), (945, 780), (6250 + FLOOR_DX, cy), "1:50")
    d.on("ANO-TEXTO")
    d.text((960, 790), "NOTAS GENERALES", 5, "L", style="ARQ-B")
    notes = ("Cotas en milímetros, niveles en metros.\\P"
             "Muros exteriores de 30 cm; tabiquería interior de 10 cm y separación de viviendas de 20 cm.\\P"
             "Estructura de pilares de hormigón de 30 x 30 cm sobre la malla de ejes A-E y 1-6.\\P"
             "Las puertas y ventanas se definen como bloques con atributos (tipo, ancho, alto y marca).\\P"
             "Superficies útiles medidas al interior de los muros.\\P"
             "Altura libre de planta 2,75 m; altura total sobre rasante 6,90 m.")
    d.mtext((960, 780), notes, 3.0, width=215, layer="ANO-TEXTO", list="number", indent=1.5)
    d.text((960, 710), "CUADRO DE CARPINTERÍAS", 5, "L", style="ARQ-B")
    rows = []
    for mk in ("P1", "P2", "P3", "V1", "V2", "V3", "V4", "V5", "V6"):
        desc, ww, hh = SCHEDULE[mk]
        rows.append([mk, desc, str(ww), str(hh), str(counts.get(mk, 0))])
    e.x("tablestyle", name="CARPINTERIA", textHeight=2.5, current=True)
    for cs in ("Title", "Header", "Data"):
        e.x("tablestyle.cellstyle", name=cs, textStyle="ARQ", align="MC")
    e.x("table", at=[960, 700], rows=len(rows), cols=5, rowHeight=7, colWidth=40, title="Puertas (P) y ventanas (V)",
        header=["MARCA", "DESCRIPCIÓN", "ANCHO", "ALTO", "UDS."], cells=rows)
    names.append(n1)

    # ---------------- A1-02: elevation and section at 1:100, details at 1:50
    n2 = "A1-02 SECCION Y ALZADO"
    new_layout(d, n2, "A1", 841, 594, 70, "ROTULO-A1", dict(
        PROYECTO="EDIFICIO RESIDENCIAL CALLE DEL EJEMPLO", TITULO="ALZADO, SECCIÓN Y DETALLES", ESCALA="1:100 / 1:50",
        FECHA="04/11/2026", HOJA="A-02 / 02", DIBUJADO="E. Ejemplo", REVISADO="R. Muestra", UNIDADES="mm"))
    viewport(d, n2, (30, 400), (240, 540), (5000, SZ0 + 1850), "1:100")
    viewport(d, n2, (255, 400), (555, 540), (SEC_OX + 9500, SZ0 + 1850), "1:100")
    viewport(d, n2, (30, 90), (190, 290), (3500, SZ0 + 3200), "1:50")
    viewport(d, n2, (205, 90), (325, 290), (SEC_OX + 10000, SZ0 + 2750), "1:50")
    d.on("ANO-TEXTO")
    d.text((30, 546), "ALZADO PRINCIPAL  1:100", 4, "L", style="ARQ-B")
    d.text((255, 546), "SECCIÓN A-A  1:100", 4, "L", style="ARQ-B")
    d.text((30, 296), "DETALLE DE FACHADA  1:50", 4, "L", style="ARQ-B")
    d.text((205, 296), "DETALLE DE ESCALERA  1:50", 4, "L", style="ARQ-B")
    d.mtext((600, 540), "LEYENDA\\PMuros de fábrica con trama de rayado.\\PElementos de hormigón en corte con trama de hormigón.\\P"
             "Acristalamiento en azul; terreno en verde.\\PEscalera: 18 contrahuellas de 16,7 cm.", 3.0, width=200, layer="ANO-TEXTO")
    names.append(n2)
    return names


def main() -> int:
    args = common.parse_args("edificio-residencial")
    e = common.open_engine(args)
    d = Draft(e)
    setup(d)
    define_blocks(d)
    draw_plan(d, 0, 0)
    draw_plan(d, 1, FLOOR_DX)
    draw_section(d)
    draw_elevation(d)
    layouts = build_layouts(d)
    common.finish(e, args, "edificio-residencial", layouts)
    e.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
