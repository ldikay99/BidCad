#!/usr/bin/env python3
"""Check that the sample drawings contain no Spanish.

Usage:
    python3 -I tools/samples/check_english.py [PATH ...]

Each PATH is a DXF file, a directory (every *.dxf and *.defects.json inside it is scanned) or a source
file. With no argument the generator sources and the README next to this script are scanned.

What is flagged:
  * Spanish accented letters and inverted punctuation (a-acute, e-acute, i-acute, o-acute, u-acute, n-tilde,
    inverted question and exclamation marks, u-diaeresis), also when a DXF stores them as \\U+XXXX escapes;
  * whole words from a Spanish word list (names, layer words, drafting and title-block vocabulary);
  * the Spanish discipline prefixes of the former layer scheme used as whole layer-name tokens.

In a DXF only text-bearing group codes are examined: names, layer / style / linetype names, TEXT, MTEXT,
ATTRIB, ATTDEF, table cell values and extended-data strings, never handles or numbers.
Exit status 0 = clean, 1 = findings, 2 = unreadable input.
"""
from __future__ import annotations

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))

ACCENTED = "áéíóúñÁÉÍÓÚÑüÜ¿¡"

# Whole-word matches, case-insensitive. Words that are also English are left out on purpose.
SPANISH_WORDS = set("""
planta plantas muro muros puerta puertas ventana ventanas escalera escaleras cocina bano salon comedor dormitorio
dormitorios pasillo recibidor vestibulo descansillo terraza contadores cuarto calle carrera avenida parque plano planos
escala fecha hoja dibujado revisado unidades norma tornillo tornillos eje ejes tapa carcasa rodamiento cojinete anillo
retencion vista seccion alzado fachada notas leyenda superficie superficies aparcamiento colegio lago rio zona zonas
verde agua parcela parcelas equipamiento urbanizacion ambito limite ejemplo muestra estudio proyecto contenido cuadro
carpinteria descripcion uds cant tolerancias codigo isometrica izquierda derecha superior inferior lista piezas pieza
ensamblaje apretar engrasar grasa cotas milimetros metros niveles nivel ancho alto largo silla cama sillon armario
banera inodoro lavabo fregadero nevera encimera mesilla escritorio banco buzones promotor cooperativa sistema
coordenadas huso ordenacion sobre para del las los una por segun salvo indicacion sube baja ciudad arbol arboles
farola uso usos residencial vivienda edificio puertas carpinterias rotulo rotulos globo globos rugosidad contorno
oculto rosca rayado tolerancia simbolos alumbrado manzanas manzana lotes lote aceras vial curvas maestras
hidrografia coordenadas mobiliario sanitarios barandilla locales marcas niveles terreno vidrio cojinete eje tapa
masa fundicion acero rodamiento conjunto soporte detalle detalles dibujo peso
""".split())

# Words of the list that are also Python keywords (only ignored when scanning source files)
SOURCE_IGNORE = {"del"}

LEGACY_PREFIXES = {"ARQ", "URB", "MEC", "RTL", "ALZ", "ANO"}

DXF_TEXT_CODES = {1, 2, 3, 4, 6, 7, 8, 9} | set(range(300, 310)) | set(range(410, 420)) | set(range(430, 440)) \
    | set(range(470, 480)) | set(range(1000, 1004))

ESCAPE = re.compile(r"\\U\+([0-9A-Fa-f]{4})")


def decode_escapes(s: str) -> str:
    return ESCAPE.sub(lambda m: chr(int(m.group(1), 16)), s)


def fold(word: str) -> str:
    """Lower-case and strip accents so that 'seccion' matches 'sección'."""
    table = str.maketrans("áéíóúñü", "aeiounu")
    return word.lower().translate(table)


def scan_text(label: str, text: str, where: str, strict_prefix: bool, ignore: frozenset[str] = frozenset()) -> list[str]:
    out: list[str] = []
    text = decode_escapes(text)
    for ch in sorted({c for c in text if c in ACCENTED}):
        out.append(f"{label}: {where}: accented/inverted character {ch!r} in {text[:70]!r}")
    for m in re.finditer(r"[A-Za-zÁÉÍÓÚÑáéíóúñüÜ]+", text):
        w = m.group(0)
        if fold(w) in SPANISH_WORDS and fold(w) not in ignore:
            out.append(f"{label}: {where}: Spanish word {w!r} in {text[:70]!r}")
        elif strict_prefix and w in LEGACY_PREFIXES:
            out.append(f"{label}: {where}: legacy Spanish prefix {w!r} in {text[:70]!r}")
    return out


def scan_dxf(path: str) -> list[str]:
    out: list[str] = []
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            lines = fh.read().split("\n")
    except OSError as exc:
        return [f"{path}: unreadable: {exc}"]
    for i in range(0, len(lines) - 1, 2):
        try:
            code = int(lines[i].strip())
        except ValueError:
            continue
        if code in DXF_TEXT_CODES:
            val = lines[i + 1].rstrip("\r")
            # a layer, style or block name is checked for legacy prefixes too
            out += scan_text(os.path.basename(path), val, f"line {i + 2} (code {code})", strict_prefix=code in (2, 3, 6, 7, 8))
    return out


def scan_source(path: str) -> list[str]:
    out: list[str] = []
    try:
        with open(path, encoding="utf-8") as fh:
            for n, line in enumerate(fh, 1):
                out += scan_text(os.path.basename(path), line.rstrip("\n"), f"line {n}", strict_prefix=True, ignore=frozenset(SOURCE_IGNORE))
    except OSError as exc:
        return [f"{path}: unreadable: {exc}"]
    return out


def targets(args: list[str]) -> list[str]:
    if not args:
        names = sorted(f for f in os.listdir(HERE) if f.endswith(".py") and f != os.path.basename(__file__))
        names += sorted(f for f in os.listdir(os.path.join(HERE, "lib")) if f.endswith(".py"))
        paths = [os.path.join(HERE, f) if f in os.listdir(HERE) else os.path.join(HERE, "lib", f) for f in names]
        return paths + [os.path.join(HERE, "README.md")]
    out: list[str] = []
    for a in args:
        if os.path.isdir(a):
            out += sorted(os.path.join(a, f) for f in os.listdir(a) if f.endswith(".dxf") or f.endswith(".defects.json"))
        else:
            out.append(a)
    return out


def main() -> int:
    findings: list[str] = []
    files = targets(sys.argv[1:])
    if not files:
        print("nothing to scan", file=sys.stderr)
        return 2
    for p in files:
        if p.endswith(".dxf"):
            findings += scan_dxf(p)
        else:
            findings += scan_source(p)
    for f in findings:
        print(f)
    print(f"scanned {len(files)} file(s): {len(findings)} finding(s)")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
