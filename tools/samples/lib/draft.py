"""Drafting helpers on top of the BidCad JSON commands (shared by the three sample drawings)."""
from __future__ import annotations

import math
from typing import Any, Callable, Iterable, Sequence

from bidcad import Engine

Pt = Sequence[float]


def r1(v: float) -> float:
    """Round to 0.001 so generated JSON is stable and compact."""
    return round(float(v), 3)


def pt(p: Pt) -> list[float]:
    return [r1(p[0]), r1(p[1])]


class Draft:
    def __init__(self, eng: Engine):
        self.e = eng
        self.layer = "0"
        self.captured: list[str] | None = None

    # ------------------------------------------------------------------ plumbing
    def _grab(self, res: Any) -> Any:
        if self.captured is not None and isinstance(res, dict):
            if "handles" in res and isinstance(res["handles"], list):
                self.captured.extend(res["handles"])
            elif "handle" in res and isinstance(res["handle"], str):
                self.captured.append(res["handle"])
        return res

    def x(self, command: str, **params: Any) -> Any:
        return self._grab(self.e.x(command, **params))

    def on(self, layer: str) -> None:
        if layer != self.layer:
            self.e.x("layer.current", name=layer)
            self.layer = layer

    def handle(self, res: Any) -> str | None:
        if isinstance(res, dict):
            if isinstance(res.get("handle"), str):
                return res["handle"]
            if res.get("handles"):
                return res["handles"][0]
        return None

    # ------------------------------------------------------------------ entities
    def line(self, a: Pt, b: Pt, layer: str | None = None):
        if layer:
            self.on(layer)
        return self.x("line", points=[pt(a), pt(b)])

    def lines(self, pts: Iterable[Pt], closed: bool = False, layer: str | None = None):
        if layer:
            self.on(layer)
        return self.x("line", points=[pt(p) for p in pts], closed=closed)

    def pline(self, verts: Sequence[Any], closed: bool = False, width: float = 0, layer: str | None = None):
        if layer:
            self.on(layer)
        vs = []
        for v in verts:
            if isinstance(v, dict):
                vs.append({"p": pt(v["p"]), "bulge": v.get("bulge", 0)})
            else:
                vs.append(pt(v))
        params: dict[str, Any] = {"vertices": vs, "closed": closed}
        if width:
            params["width"] = width
        return self.x("pline", **params)

    def rect(self, a: Pt, b: Pt, layer: str | None = None, **kw: Any):
        if layer:
            self.on(layer)
        return self.x("rectang", p1=pt(a), p2=pt(b), **kw)

    def circle(self, c: Pt, r: float, layer: str | None = None):
        if layer:
            self.on(layer)
        return self.x("circle", center=pt(c), radius=r1(r))

    def arc(self, c: Pt, r: float, a0: float, a1: float, layer: str | None = None):
        if layer:
            self.on(layer)
        return self.x("arc", center=pt(c), radius=r1(r), start=r1(a0 % 360), end=r1(a1 % 360))

    def ellipse(self, c: Pt, major: Pt, ratio: float, layer: str | None = None, **kw: Any):
        if layer:
            self.on(layer)
        return self.x("ellipse", center=pt(c), major=pt(major), ratio=ratio, **kw)

    def spline(self, fit: Sequence[Pt], closed: bool = False, layer: str | None = None):
        if layer:
            self.on(layer)
        return self.x("spline", fit=[pt(p) for p in fit], closed=closed)

    def text(self, at: Pt, s: str, h: float, j: str = "L", rot: float = 0, layer: str | None = None, style: str | None = None):
        if layer:
            self.on(layer)
        p: dict[str, Any] = {"at": pt(at), "text": s, "height": h, "justify": j}
        if rot:
            p["rotation"] = rot
        if style:
            p["style"] = style
        return self.x("text", **p)

    def mtext(self, at: Pt, s: str, h: float, width: float = 0, layer: str | None = None, **kw: Any):
        if layer:
            self.on(layer)
        p: dict[str, Any] = {"at": pt(at), "text": s, "height": h}
        if width:
            p["width"] = width
        p.update(kw)
        return self.x("mtext", **p)

    def hatch(self, handles: Sequence[str] | None = None, points: Sequence[Pt] | None = None, pattern: str = "ANSI31",
              scale: float = 1, angle: float = 0, layer: str | None = None, **kw: Any):
        if layer:
            self.on(layer)
        p: dict[str, Any] = {"pattern": pattern, "scale": scale, "angle": angle}
        if handles:
            p["handles"] = list(handles)
        if points:
            p["points"] = [pt(q) for q in points]
        p.update(kw)
        return self.x("hatch", **p)

    def solid(self, verts: Sequence[Pt], layer: str | None = None):
        """A solid-filled polygon (closed polyline + SOLID hatch)."""
        h = self.handle(self.pline(verts, closed=True, layer=layer))
        if h:
            self.x("hatch", handles=[h], pattern="SOLID")
        return h

    # ------------------------------------------------------------------ dimensions
    def dim(self, a: Pt, b: Pt, at: Pt, layer: str | None = None, **kw: Any):
        if layer:
            self.on(layer)
        return self.x("dimlinear", p1=pt(a), p2=pt(b), at=pt(at), **kw)

    def chain(self, pts: Sequence[Pt], at_axis: str, offset: float, layer: str | None = None):
        """A dimension chain through consecutive points; `at_axis` 'x' = horizontal chain at y=offset."""
        if layer:
            self.on(layer)
        a, b = pts[0], pts[1]
        mid = ((a[0] + b[0]) / 2, offset) if at_axis == "x" else (offset, (a[1] + b[1]) / 2)
        self.x("dimlinear", p1=pt(a), p2=pt(b), at=pt(mid))
        if len(pts) > 2:
            self.x("dimcontinue", points=[pt(p) for p in pts[2:]])

    # ------------------------------------------------------------------ blocks
    def define_block(self, name: str, base: Pt, build: Callable[[], None], description: str = "") -> None:
        """Draw `build()` on layer 0 (so the block follows the layer it is inserted on) and make it a block."""
        keep = self.layer
        self.on("0")
        self.captured = []
        try:
            build()
        finally:
            hs, self.captured = self.captured, None
        if hs:
            params: dict[str, Any] = {"name": name, "base": pt(base), "handles": hs, "keep": "delete"}
            if description:
                params["description"] = description
            self.e.x("block", **params)
        self.on(keep)

    def insert(self, name: str, at: Pt, rot: float = 0, scale: float | Sequence[float] = 1, layer: str | None = None, **attribs: str):
        if layer:
            self.on(layer)
        p: dict[str, Any] = {"name": name, "at": pt(at)}
        if rot:
            p["rotation"] = r1(rot)
        if scale != 1:
            p["scale"] = list(scale) if not isinstance(scale, (int, float)) else scale
        if attribs:
            p["attribs"] = {k: str(v) for k, v in attribs.items()}
        return self.x("insert", **p)

    def attdef(self, tag: str, at: Pt, h: float, default: str = "", prompt: str = "", invisible: bool = False, justify: str | None = None):
        p: dict[str, Any] = {"tag": tag, "prompt": prompt or tag, "default": default, "at": pt(at), "height": h, "invisible": invisible}
        if justify:
            p["justify"] = justify
        return self.x("attdef", **p)


def polar(c: Pt, r: float, deg: float) -> tuple[float, float]:
    a = math.radians(deg)
    return (c[0] + r * math.cos(a), c[1] + r * math.sin(a))


def fmt_area(a: float) -> str:
    """Area in m2 with a decimal comma."""
    return f"{a:.2f}".replace(".", ",") + " m²"
