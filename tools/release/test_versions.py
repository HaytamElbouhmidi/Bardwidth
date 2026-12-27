"""Run the pre-publication checks on a copy of the version inputs."""

from pathlib import Path
import shutil
import tempfile
import tomllib
import unittest

from check_versions import check
from resolve import Rejected


class Versions(unittest.TestCase):
    def setUp(self):
        source = Path(__file__).resolve().parents[2]
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for name in ("Cargo.toml", "Cargo.lock", "linux/install-portable.py", "windows/store-assets.json"):
            (self.root / name).parent.mkdir(exist_ok=True)
            shutil.copyfile(source / name, self.root / name)
        self.core = tomllib.loads((self.root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        self.tag = "v" + self.core

    def test_display_and_update_versions(self):
        self.assertEqual(check(self.root, self.tag), self.core + ".0")
        for tag in (self.tag + ".0", "v0.0.0"):
            with self.assertRaises(Rejected):
                check(self.root, tag)

    def test_version_drift_stops_publication(self):
        for file in ("Cargo.lock", "linux/install-portable.py", "windows/store-assets.json"):
            with self.subTest(file=file):
                path = self.root / file
                original = path.read_text(encoding="utf-8")
                path.write_text(original.replace(f'"{self.core}"', '"0.0.0"'), encoding="utf-8")
                with self.assertRaises(Rejected):
                    check(self.root, self.tag)
                path.write_text(original, encoding="utf-8")
        (self.root / "docs").mkdir()
        (self.root / "docs" / f"release-{self.tag}.md").write_text("# Bardwidth 0.0.0.0\n", encoding="utf-8")
        with self.assertRaises(Rejected):
            check(self.root, self.tag)
