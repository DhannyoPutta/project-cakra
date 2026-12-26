"""Writes SHA256SUMS over everything the exam depends on. Only for setting the exam.

The README is left out, because the result is written there.
"""

import hashlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
KEEP = ["answers.py", "cases.py", "exam.py", "make_truth.py", "measurements.json", "reading.py",
        "seal.py", "tables.py", "targets.json", "truth.json", "truth.py"]
files = [HERE / k for k in KEEP] + sorted(p for d in ("cases", "packages") for p in (HERE / d).rglob("*")
                                          if p.is_file() and "__pycache__" not in p.parts)
(HERE / "SHA256SUMS").write_text(
    "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(HERE)}\n" for p in files))
print(f"{len(files)} files")
