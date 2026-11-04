#!/usr/bin/env python3
"""Build every sample drawing: DXF, a model-space PNG and one PDF/PNG per layout (see README.md)."""
from __future__ import annotations

import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPTS = ["residential_building.py", "mechanical_assembly.py", "subdivision_site_plan.py"]


def main() -> int:
    status = 0
    for script in SCRIPTS:
        print(f"== {script}")
        r = subprocess.run([sys.executable, os.path.join(HERE, script), *sys.argv[1:]])
        status = status or r.returncode
    return status


if __name__ == "__main__":
    sys.exit(main())
