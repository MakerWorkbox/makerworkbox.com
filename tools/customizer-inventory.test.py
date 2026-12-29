"""Offline checks using only generated fixtures and the Python standard library."""

import hashlib
import io
from pathlib import Path
import runpy
import tempfile
import unittest
import zipfile


inventory = runpy.run_path(str(Path(__file__).with_name("customizer-inventory.py")))["inventory"]


def archive(name, data):
    output = io.BytesIO()
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as package:
        package.writestr(name, data)
    return output.getvalue()


class InventoryTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_nested_and_renamed(self):
        data = b"// GridFlock"
        (self.root / "z.js").write_bytes(data)
        (self.root / "a.bin").write_bytes(archive("model.3mf", archive("../name", data)))
        rows = inventory(self.root)
        self.assertEqual(rows, inventory(self.root))
        self.assertEqual([row["path"] for row in rows], [
            ["a.bin"], ["a.bin", "model.3mf"], ["a.bin", "model.3mf", "../name"], ["z.js"]])
        for row in rows[2:]:
            self.assertEqual(row["sha256"], hashlib.sha256(data).hexdigest())
            self.assertEqual(row["markers"], ["gridflock"])

    def test_incomplete_input(self):
        with self.assertRaisesRegex(ValueError, "Empty"):
            inventory(self.root)
        (self.root / "bad.zip").write_bytes(b"truncated")
        with self.assertRaises(zipfile.BadZipFile):
            inventory(self.root)

    def test_directory_payload(self):
        (self.root / "invalid.zip").write_bytes(archive("hidden/", b"gridflock"))
        with self.assertRaisesRegex(ValueError, "directory"):
            inventory(self.root)

    def test_depth_limit(self):
        data = b"x"
        for _ in range(8):
            data = archive("inner", data)
        (self.root / "outer.zip").write_bytes(data)
        with self.assertRaisesRegex(ValueError, "limit"):
            inventory(self.root)


if __name__ == "__main__":
    unittest.main()
