"""Run from the repository root with python -m tools.vintage.pcbench.bench."""

import sys
from pathlib import Path

# Share the catalogue and digest helpers with the standalone vintage tools.
sys.path.append(str(Path(__file__).resolve().parents[2]))
