"""What is in the file of trips: columns, types and how many rows."""

from pathlib import Path

import pyarrow.parquet as pq


def run(trips: Path):
    file = pq.ParquetFile(trips)
    lines = [f"{file.metadata.num_rows} rows"]
    for field in file.schema_arrow:
        lines.append(f"- {field.name}: {field.type}")
    return "\n".join(lines) + "\n"
