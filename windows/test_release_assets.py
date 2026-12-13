#!/usr/bin/env python3
"""Bardwidth 0.14.0 | Publishing payload comparison regression checks."""

from pathlib import Path
import tempfile
import unittest
import warnings
import zipfile

from verify_release_assets import verify


class PublishedPayloadTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        (self.root / "Bardwidth.exe").write_bytes(b"verified fixture bytes")
        self.archive = self.root / "download.zip"

    def write_archive(self, entries):
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", UserWarning)
            with zipfile.ZipFile(self.archive, "w", zipfile.ZIP_DEFLATED) as package:
                for name, contents in entries:
                    package.writestr(zipfile.ZipInfo(name, (2020, 1, 1, 0, 0, 0)), contents)

    def test_payload_comparison_does_not_depend_on_zip_timestamps(self):
        self.write_archive([("Bardwidth.exe", b"verified fixture bytes")])
        verify(self.archive, self.root, {"Bardwidth.exe"})

    def test_same_size_tampering_is_rejected(self):
        self.write_archive([("Bardwidth.exe", b"modified fixture bytes")])
        with self.assertRaises(ValueError):
            verify(self.archive, self.root, {"Bardwidth.exe"})

    def test_missing_duplicate_and_unexpected_files_are_rejected(self):
        for entries in [
            [],
            [("Bardwidth.exe", b"verified fixture bytes")] * 2,
            [("Bardwidth.exe", b"verified fixture bytes"), ("extra.exe", b"extra")],
        ]:
            with self.subTest(entries=entries):
                self.write_archive(entries)
                with self.assertRaises(ValueError):
                    verify(self.archive, self.root, {"Bardwidth.exe"})


if __name__ == "__main__":
    unittest.main()
