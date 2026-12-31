from pathlib import Path
import json


def save_manifest(path: Path, parcels: list) -> None:
    path.write_text(json.dumps(parcels, indent=2), encoding="utf-8")
