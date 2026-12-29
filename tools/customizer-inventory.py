"""Inventory a local distribution directory, including ZIP and 3MF members."""

import argparse
import hashlib
import io
import json
from pathlib import Path
import sys
import zipfile


# Review hints only. Notices and UI strings can mention the same names.
MARKERS = (b"gridfinity extended", b"gridfinity_extended", b"gridflock",
           b"rugged-box", b"cullenect.scad", b"sbc_case_builder",
           b"sbc_models.cfg", b"storehouse.scad")
MAX_DEPTH = 6
MAX_FILES = 50_000
MAX_BYTES = 512 * 1024**2
MAX_FILE = 96 * 1024**2


def inventory(root):
    if root.is_symlink() or root.is_junction() or not root.is_dir():
        raise ValueError("Expected a local distribution directory")
    rows = []
    total = 0

    def inspect(parts, size, read):
        nonlocal total
        total += size
        if (len(rows) >= MAX_FILES or len(parts) > MAX_DEPTH + 1
                or total > MAX_BYTES or size > MAX_FILE):
            raise ValueError(f"Inventory limit exceeded at {parts!r}")
        data = read()
        if len(data) != size:
            raise ValueError(f"Size changed at {parts!r}")
        lower = data.lower()
        hits = [marker.decode() for marker in MARKERS if marker in lower]
        del lower
        rows.append(dict(path=parts, bytes=size, sha256=hashlib.sha256(data).hexdigest(),
                         markers=hits))
        # Never extract archive entries or open member names on the host.
        if parts[-1].lower().endswith((".zip", ".3mf")) or data.startswith(b"PK\x03\x04"):
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                for item in sorted(archive.infolist(), key=lambda info: info.filename):
                    if item.is_dir() and item.file_size:
                        raise ValueError(f"Unexpected directory payload in {parts!r}")
                    if not item.is_dir():
                        inspect([*parts, item.filename], item.file_size,
                                lambda: archive.read(item))

    def visit(directory):
        for path in sorted(directory.iterdir(), key=lambda p: p.name):
            if path.is_symlink() or path.is_junction():
                raise ValueError(f"Unexpected link at {path.relative_to(root)}")
            if path.is_dir():
                visit(path)
            elif path.is_file():
                inspect([path.relative_to(root).as_posix()], path.stat().st_size, path.read_bytes)
            else:
                raise ValueError(f"Unexpected file type at {path.relative_to(root)}")

    visit(root)
    if not rows:
        raise ValueError("Empty distribution")
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    try:
        json.dump(inventory(args.directory), sys.stdout, indent=2)
        print()
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile) as error:
        parser.error(str(error))
