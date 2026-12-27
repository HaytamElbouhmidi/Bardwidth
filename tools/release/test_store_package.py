"""Offline Store upload tests. No Partner Center credentials or signed executables."""

import hashlib
import json
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import zipfile

if __package__:
    from . import store_package as store
else:
    import store_package as store


TAG = "v2.0.2"
NAME = "Bardwidth-Store-x64-2.0.2.0.msix"
EXE = b"fixture executable"
MANIFEST = f"""<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
  <Identity Name="{store.IDENTITY}" Publisher="{store.PUBLISHER}"
            Version="2.0.2.0" ProcessorArchitecture="x64"/>
  <Applications><Application Id="Bardwidth" Executable="Bardwidth.exe"/></Applications>
</Package>"""


class StorePackage(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.source = root / "input"
        self.source.mkdir()
        self.path = self.source / NAME
        self.report = self.source / "publishing-report.json"
        self.output = root / "upload.zip"
        self.make_package()

    def make_package(self, manifest=MANIFEST, exe=EXE, extra=None):
        with zipfile.ZipFile(self.path, "w", zipfile.ZIP_DEFLATED) as archive:
            if manifest is not None:
                archive.writestr("AppxManifest.xml", manifest)
            if exe is not None:
                archive.writestr("Bardwidth.exe", exe)
            if extra is not None:
                archive.writestr(extra, b"extra")
        self.fields = {
            "IdentityName": store.IDENTITY, "Publisher": store.PUBLISHER,
            "ApplicationVersion": "2.0.2", "PackageVersion": "2.0.2.0", "Package": NAME,
            "Sha256": hashlib.sha256(self.path.read_bytes()).hexdigest(),
            "ApplicationSha256": hashlib.sha256(EXE).hexdigest(),
        }
        self.report.write_text(json.dumps(self.fields), encoding="utf-8")

    def reject(self, tag=TAG):
        with self.assertRaises((store.Rejected, ValueError)):
            store.prepare(self.source, tag, self.output)
        self.assertFalse(self.output.exists())

    def test_only_the_exact_package_is_uploaded(self):
        folder = self.source / "package"
        folder.mkdir()
        (folder / "AppxManifest.xml").write_bytes(MANIFEST.encode())
        self.assertEqual(store.prepare(self.source, TAG, self.output), (NAME, "2.0.2.0"))
        with zipfile.ZipFile(self.output) as upload:
            self.assertEqual(upload.namelist(), [NAME])
            self.assertEqual(upload.read(NAME), self.path.read_bytes())

    def test_version_alignment_and_legacy_packages(self):
        versions = [
            ("v0.19.0", "1.19.0.0"), ("v1.0.0", "2.0.0.0"), ("v1.0.1", "2.0.1.0"),
            ("v2.0.2", "2.0.2.0"), ("v2.0.10", "2.0.10.0"), ("v2.1.0", "2.1.0.0"),
            ("v3.0.0", "3.0.0.0"), ("v65535.65535.65535", "65535.65535.65535.0"),
        ]
        for tag, expected in versions:
            with self.subTest(tag=tag):
                self.assertEqual(store.package_version(tag), expected)

    def test_bad_tags_collisions_and_range(self):
        for tag in ["1.0.1", "v2.0.02", "v2.0.2-rc", "v2.0.2/../", "v2.0.2\n",
                    "v1.0.2", "v1.1.0", "v2.0.0", "v2.0.1",
                    "v65536.0.1", "v2.65536.1", "v2.0.65536"]:
            with self.subTest(tag=tag), self.assertRaises(store.Rejected):
                store.package_version(tag)
        for tag in ["v1.0.1", "v2.0.3", "v3.0.2"]:
            with self.subTest(tag=tag):
                self.reject(tag)

    def test_rejects_offset_in_new_manifest(self):
        self.make_package(manifest=MANIFEST.replace("2.0.2.0", "3.0.2.0"))
        self.reject()

    def test_report_must_match_each_field(self):
        for field in self.fields:
            with self.subTest(field=field):
                self.report.write_text(json.dumps(self.fields | {field: "../wrong"}), encoding="utf-8")
                self.reject()
        for text in ["[]", "{", '{"Package":"bad",' + json.dumps(self.fields)[1:]]:
            self.report.write_text(text, encoding="utf-8")
            self.reject()
        self.report.unlink()
        self.reject()

    def test_corrupt_archive_and_changed_exe(self):
        self.path.write_bytes(b"bad")
        self.fields["Sha256"] = hashlib.sha256(b"bad").hexdigest()
        self.report.write_text(json.dumps(self.fields), encoding="utf-8")
        self.reject()
        for exe in [None, b"", b"changed executable"]:
            self.make_package(exe=exe)
            self.reject()

    def test_checks_embedded_manifest_even_with_matching_report_hash(self):
        for text in [None, "invalid XML", "<!DOCTYPE Package>" + MANIFEST, " " * (store.MIB + 1),
                     MANIFEST.replace("</Applications>", '<Application Id="Other"/></Applications>'),
                     *(MANIFEST.replace(value, "wrong") for value in [
                         store.IDENTITY, store.PUBLISHER, "2.0.2.0", "x64", "Bardwidth.exe",
                         'Id="Bardwidth"', "foundation/windows10"])]:
            self.make_package(manifest=text)
            self.reject()

    def test_rejects_unsafe_archive_paths_and_links(self):
        link = zipfile.ZipInfo("link")
        link.external_attr = stat.S_IFLNK << 16
        # ZipInfo normalizes backslashes when constructed on Windows.
        backslash = zipfile.ZipInfo("dir/file")
        backslash.filename = "dir\\file"
        for path in [link, "bardwidth.EXE", "appxmanifest.xml", "../other", "/absolute",
                     "C:/root", backslash, "file:stream", "dir//file", "name./app"]:
            with self.subTest(path=path):
                self.make_package(extra=path)
                self.reject()

    def test_rejects_multiple_packages_or_inconsistent_export(self):
        other = self.source / "another.MSIX"
        other.write_bytes(b"other")
        self.reject()
        other.unlink()
        folder = self.source / "package"
        folder.mkdir()
        (folder / NAME).write_bytes(b"other")
        self.reject()
        (folder / NAME).unlink()
        (folder / "AppxManifest.xml").write_bytes(b"other")
        self.reject()

    def test_no_overwrite(self):
        self.output.write_bytes(b"previous")
        with self.assertRaises(store.Rejected):
            store.prepare(self.source, TAG, self.output)
        self.assertEqual(self.output.read_bytes(), b"previous")

    def test_rejects_symlink_input(self):
        with patch.object(Path, "lstat") as info:
            info.return_value.st_mode = stat.S_IFLNK
            with self.assertRaises(store.Rejected):
                store._check_path(self.path)
            info.return_value.st_mode = stat.S_IFREG
            info.return_value.st_file_attributes = stat.FILE_ATTRIBUTE_REPARSE_POINT
            with self.assertRaises(store.Rejected):
                store._check_path(self.path)


if __name__ == "__main__":
    unittest.main()
