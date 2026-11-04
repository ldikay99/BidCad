"""Union of axis-aligned rectangles as closed outlines (outer loops and holes).

Used to draw wall masses as clean closed polylines (no overlapping outlines at T-junctions and
corners) so one hatch fills the whole wall mass. Pure Python, deterministic.
"""
from __future__ import annotations

Rect = tuple[float, float, float, float]  # x1, y1, x2, y2 with x1 < x2 and y1 < y2
Pt = tuple[float, float]


def union_loops(rects: list[Rect]) -> list[list[Pt]]:
    """Return the boundary loops of the union (outer loops counter-clockwise, holes clockwise).

    Collinear vertices are removed. Cells are the grid formed by every rectangle coordinate, so the
    cost is O(n^2) in the number of distinct coordinates, which is fine for building plans.
    """
    xs = sorted({v for r in rects for v in (r[0], r[2])})
    ys = sorted({v for r in rects for v in (r[1], r[3])})
    xi = {v: i for i, v in enumerate(xs)}
    yi = {v: i for i, v in enumerate(ys)}
    nx, ny = len(xs) - 1, len(ys) - 1
    cover = [[False] * ny for _ in range(nx)]
    for x1, y1, x2, y2 in rects:
        for i in range(xi[x1], xi[x2]):
            for j in range(yi[y1], yi[y2]):
                cover[i][j] = True

    def filled(i: int, j: int) -> bool:
        return 0 <= i < nx and 0 <= j < ny and cover[i][j]

    # Directed boundary edges with the filled cell on the left (counter-clockwise outer loops).
    edges: dict[tuple[int, int], list[tuple[int, int]]] = {}

    def add(a: tuple[int, int], b: tuple[int, int]) -> None:
        edges.setdefault(a, []).append(b)

    for i in range(nx):
        for j in range(ny):
            if not cover[i][j]:
                continue
            if not filled(i, j - 1):
                add((i, j), (i + 1, j))
            if not filled(i + 1, j):
                add((i + 1, j), (i + 1, j + 1))
            if not filled(i, j + 1):
                add((i + 1, j + 1), (i, j + 1))
            if not filled(i - 1, j):
                add((i, j + 1), (i, j))

    loops: list[list[Pt]] = []
    while edges:
        start = min(edges)
        loop = [start]
        cur = start
        prev_dir = None
        while True:
            outs = edges[cur]
            # At a pinch vertex prefer a left turn so loops stay simple.
            nxt = outs[0]
            if len(outs) > 1 and prev_dir is not None:
                def turn(o: tuple[int, int]) -> int:
                    d = (o[0] - cur[0], o[1] - cur[1])
                    return prev_dir[0] * d[1] - prev_dir[1] * d[0]
                nxt = max(outs, key=turn)
            outs.remove(nxt)
            if not outs:
                del edges[cur]
            prev_dir = (nxt[0] - cur[0], nxt[1] - cur[1])
            cur = nxt
            if cur == start:
                break
            loop.append(cur)
        loops.append(_simplify([(xs[a], ys[b]) for a, b in loop]))
    return loops


def _simplify(pts: list[Pt]) -> list[Pt]:
    out: list[Pt] = []
    n = len(pts)
    for k in range(n):
        a, b, c = pts[k - 1], pts[k], pts[(k + 1) % n]
        if (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) != 0:
            out.append(b)
    return out


def area(loop: list[Pt]) -> float:
    s = 0.0
    for k in range(len(loop)):
        x1, y1 = loop[k]
        x2, y2 = loop[(k + 1) % len(loop)]
        s += x1 * y2 - x2 * y1
    return s / 2.0


def subtract_openings(rects: list[Rect], openings: list[Rect]) -> list[Rect]:
    """Cut `openings` out of `rects` (all axis-aligned), returning disjoint rectangles."""
    cur = list(rects)
    for ox1, oy1, ox2, oy2 in openings:
        nxt: list[Rect] = []
        for x1, y1, x2, y2 in cur:
            if ox2 <= x1 or ox1 >= x2 or oy2 <= y1 or oy1 >= y2:
                nxt.append((x1, y1, x2, y2))
                continue
            if y1 < oy1:
                nxt.append((x1, y1, x2, oy1))
            if y2 > oy2:
                nxt.append((x1, oy2, x2, y2))
            my1, my2 = max(y1, oy1), min(y2, oy2)
            if x1 < ox1:
                nxt.append((x1, my1, ox1, my2))
            if x2 > ox2:
                nxt.append((ox2, my1, x2, my2))
        cur = nxt
    return cur
