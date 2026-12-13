#!/usr/bin/env python3
"""Bardwidth v0.18.0 | Portable archive safety and existing-file preservation."""

import copy
import gzip
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import stat
import tarfile
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("portable_installer", Path(__file__).with_name("install-portable.py"))
installer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(installer)


class PortableInstallTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.home = Path(self.temporary.name)
        self.destination = self.home / ".local" / "opt" / "Bardwidth"
        self.desktop = self.home / ".local" / "share" / "applications" / "bardwidth-portable.desktop"
        header = bytearray(64)
        header[:7] = b"\x7fELF\x02\x01\x01"
        header[16:20] = b"\x03\x00\x3e\x00"
        self.files = {
            "bardwidth-bin": bytes(header),
            "Bardwidth": b'#!/bin/sh\nexec "./bardwidth-bin" "$@"\n',
            "README.md": b"Bardwidth fixture\n",
            "LICENSE": b"GPL-3.0\n",
            "THIRD-PARTY-NOTICES.md": b"Fixture notices\n",
            "version.txt": b"0.18.0\n",
            "portable-update.json": json.dumps({
                "format": 1,
                "product": "Bardwidth",
                "distribution": "portable-linux-x64",
                "version": "0.18.0",
            }).encode(),
            "vision/text-detection.onnx": b"fixture detection model",
            "vision/text-recognition.onnx": b"fixture recognition model",
            "docs/release-v0.18.0.md": b"Fixture release notes\n",
        }
        model_hashes = {name: hashlib.sha256(self.files[name]).hexdigest() for name in installer.MODEL_HASHES}
        self.model_patch = patch.object(installer, "MODEL_HASHES", model_hashes)
        self.model_patch.start()
        self.addCleanup(self.model_patch.stop)

    def archive(self, files=None, extra=(), name="release.tar.gz"):
        path = self.home / name
        with tarfile.open(path, "w:gz", format=tarfile.USTAR_FORMAT) as image:
            for relative, content in (self.files if files is None else files).items():
                entry = tarfile.TarInfo(f"{installer.ARCHIVE_ROOT}/{relative}")
                entry.size = len(content)
                entry.mode = 0o7777
                image.addfile(entry, io.BytesIO(content))
            for entry, content in extra:
                image.addfile(entry, io.BytesIO(content))
        return path

    def install(self, archive):
        installer.install_archive(archive, "0.18.0", self.destination, self.desktop, self.home)

    def test_installs_verified_files_and_launcher_without_changing_library(self):
        library = self.home / ".local" / "share" / "Bardwidth" / "library.json"
        library.parent.mkdir(parents=True)
        library.write_bytes(b"existing library and preferences")
        self.install(self.archive())
        self.assertEqual(library.read_bytes(), b"existing library and preferences")
        self.assertEqual((self.destination / "version.txt").read_bytes(), b"0.18.0\n")
        self.assertEqual(stat.S_IMODE((self.destination / "bardwidth-bin").stat().st_mode), 0o755)
        self.assertEqual(stat.S_IMODE((self.destination / "portable-update.json").stat().st_mode), 0o644)
        self.assertEqual(stat.S_IMODE(self.desktop.stat().st_mode), 0o644)
        self.assertIn(f'Exec="{self.destination}/Bardwidth"\n', self.desktop.read_text())

    def test_preserves_existing_installation_and_launcher(self):
        archive = self.archive()
        self.destination.mkdir(parents=True)
        existing = self.destination / "personal-file.txt"
        existing.write_bytes(b"keep exactly")
        with self.assertRaises(installer.InstallError):
            self.install(archive)
        self.assertEqual(existing.read_bytes(), b"keep exactly")
        self.assertFalse(self.desktop.exists())
        existing.unlink()
        self.destination.rmdir()
        self.desktop.parent.mkdir(parents=True)
        self.desktop.write_bytes(b"existing desktop entry")
        with self.assertRaises(installer.InstallError):
            self.install(archive)
        self.assertEqual(self.desktop.read_bytes(), b"existing desktop entry")
        self.assertFalse(self.destination.exists())

    def test_sync_failure_preserves_library_and_leaves_application_unpublished(self):
        self.destination.parent.mkdir(parents=True)
        self.desktop.parent.mkdir(parents=True)
        library = self.home / ".local" / "share" / "Bardwidth" / "library.json"
        library.parent.mkdir()
        library.write_bytes(b"preserve saved preferences")
        archive = self.archive()
        with patch.object(installer.os, "fsync", side_effect=OSError("simulated storage failure")):
            with self.assertRaises(OSError):
                self.install(archive)
        self.assertEqual(library.read_bytes(), b"preserve saved preferences")
        self.assertFalse(self.destination.exists())
        self.assertFalse(self.desktop.exists())

    def test_atomic_publish_does_not_replace_a_directory_created_during_install(self):
        staged = self.home / "staged"
        staged.mkdir()
        (staged / "new").write_bytes(b"new")
        existing = self.home / "existing"
        existing.mkdir()
        (existing / "keep").write_bytes(b"existing")
        with self.assertRaises(FileExistsError):
            installer.rename_fresh(staged, existing)
        self.assertEqual((existing / "keep").read_bytes(), b"existing")
        self.assertTrue((staged / "new").is_file())

    def test_rejects_symlinked_install_parent(self):
        actual = self.home / "other"
        actual.mkdir()
        (self.home / ".local").symlink_to(actual, target_is_directory=True)
        with self.assertRaises(installer.InstallError):
            self.install(self.archive())
        self.assertEqual(list(actual.iterdir()), [])

    def test_rejects_archive_paths_links_special_files_and_duplicates(self):
        attacks = [
            ("../outside", tarfile.REGTYPE),
            ("/outside", tarfile.REGTYPE),
            (f"{installer.ARCHIVE_ROOT}/../outside", tarfile.REGTYPE),
            (f"{installer.ARCHIVE_ROOT}/docs/../../outside", tarfile.REGTYPE),
            (f"{installer.ARCHIVE_ROOT}/docs/nested/file.md", tarfile.REGTYPE),
            (f"{installer.ARCHIVE_ROOT}/docs/attack.md", tarfile.SYMTYPE),
            (f"{installer.ARCHIVE_ROOT}/docs/attack.md", tarfile.LNKTYPE),
            (f"{installer.ARCHIVE_ROOT}/docs/attack.md", tarfile.FIFOTYPE),
            (f"{installer.ARCHIVE_ROOT}/docs/attack.md", tarfile.CHRTYPE),
            (f"{installer.ARCHIVE_ROOT}/README.md", tarfile.REGTYPE),
        ]
        for index, (name, kind) in enumerate(attacks):
            with self.subTest(name=name, kind=kind):
                entry = tarfile.TarInfo(name)
                entry.type = kind
                entry.linkname = str(self.home / "outside") if kind in (tarfile.SYMTYPE, tarfile.LNKTYPE) else ""
                content = b"attack" if kind == tarfile.REGTYPE else b""
                entry.size = len(content)
                archive = self.archive(extra=[(entry, content)], name=f"attack-{index}.tar.gz")
                with self.assertRaises((installer.InstallError, tarfile.TarError)):
                    self.install(archive)
                self.assertFalse(self.destination.exists())
                self.assertFalse(self.desktop.exists())
                self.assertFalse((self.home / "outside").exists())

    def test_rejects_mismatched_release_marker_missing_files_and_invalid_binary(self):
        mutations = [
            {"version.txt": b"0.9.0\n"},
            {"portable-update.json": self.files["portable-update.json"].replace(b'"format": 1', b'"format": true')},
            {"portable-update.json": self.files["portable-update.json"][:-1] + b', "extra": true}'},
            {"bardwidth-bin": b"not an executable"},
            {"vision/text-detection.onnx": b"changed model"},
        ]
        for index, changes in enumerate(mutations):
            with self.subTest(index=index):
                archive = self.archive(self.files | changes, name=f"mismatch-{index}.tar.gz")
                with self.assertRaises(installer.InstallError):
                    self.install(archive)
                self.assertFalse(self.destination.exists())
        missing = self.files.copy()
        del missing["portable-update.json"]
        with self.assertRaises(installer.InstallError):
            self.install(self.archive(missing, name="missing.tar.gz"))

    def test_enforces_archive_file_count_size_and_expansion_limits(self):
        archive = self.archive()
        for limit, value in (("MAX_ARCHIVE", 1), ("MAX_EXPANDED", 1), ("MAX_FILES", 1)):
            with self.subTest(limit=limit), patch.object(installer, limit, value):
                with self.assertRaises(installer.InstallError):
                    self.install(archive)
                self.assertFalse(self.destination.exists())
        with patch.dict(installer.FILE_LIMITS, {"bardwidth-bin": 32}):
            with self.assertRaises(installer.InstallError):
                self.install(archive)

    def test_rejects_trailing_payload_and_excessive_compressed_padding(self):
        for index, trailer in enumerate((b"unlisted payload", b"\0" * (installer.MIB + 1))):
            with self.subTest(index=index):
                archive = self.archive(name=f"trailing-{index}.tar.gz")
                with gzip.open(archive, "ab") as output:
                    output.write(trailer)
                with self.assertRaises(installer.InstallError):
                    self.install(archive)
                self.assertFalse(self.destination.exists())

    def test_rejects_changed_download_and_wrong_release_asset(self):
        release = ("0.18.0", "https://github.com/official", 3, hashlib.sha256(b"abc").hexdigest())
        with patch.object(installer, "open_https", return_value=io.BytesIO(b"xyz")):
            with self.assertRaises(installer.InstallError):
                installer.download_release(release, self.home / "changed.tar.gz")
        good = {
            "tag_name": "v0.18.0", "draft": False, "prerelease": False,
            "assets": [{
                "name": installer.ARCHIVE_NAME,
                "browser_download_url": f"https://github.com/{installer.REPOSITORY}/releases/download/v0.18.0/{installer.ARCHIVE_NAME}",
                "size": 3,
                "digest": "sha256:" + "a" * 64,
            }],
        }
        for changes in ({"digest": None}, {"browser_download_url": "https://example.org/release.tar.gz"}, {"size": installer.MAX_ARCHIVE + 1}):
            metadata = copy.deepcopy(good)
            metadata["assets"][0].update(changes)
            with self.subTest(changes=changes), patch.object(installer, "open_https", return_value=io.BytesIO(json.dumps(metadata).encode())):
                with self.assertRaises(installer.InstallError):
                    installer.latest_release()
        for tag in ("v00.18.0", "v0.018.0", "v0.18.00"):
            metadata = copy.deepcopy(good)
            metadata["tag_name"] = tag
            metadata["assets"][0]["browser_download_url"] = good["assets"][0]["browser_download_url"].replace("v0.18.0", tag)
            with self.subTest(tag=tag), patch.object(installer, "open_https", return_value=io.BytesIO(json.dumps(metadata).encode())):
                with self.assertRaisesRegex(installer.InstallError, "leading zeros"):
                    installer.latest_release()


@unittest.skipUnless(os.environ.get("BARDWIDTH_TEST_LINUX_ARCHIVE"), "Set BARDWIDTH_TEST_LINUX_ARCHIVE to check the built portable release.")
class BuiltPortableArchiveTests(unittest.TestCase):
    def test_built_archive_installs_native_layout_and_desktop_entry(self):
        archive = Path(os.environ["BARDWIDTH_TEST_LINUX_ARCHIVE"]).resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="bardwidth-package-test-") as temporary:
            home = Path(temporary)
            destination = home / ".local" / "opt" / "Bardwidth"
            desktop = home / ".local" / "share" / "applications" / "bardwidth-portable.desktop"
            library = home / ".local" / "share" / "Bardwidth" / "library.json"
            library.parent.mkdir(parents=True)
            library.write_bytes(b"disposable library preservation check")
            installer.install_archive(archive, installer.VERSION, destination, desktop, home)
            for relative in installer.FILE_LIMITS:
                self.assertTrue((destination / relative).is_file(), relative)
            for relative in ("Bardwidth", "bardwidth-bin"):
                self.assertEqual(stat.S_IMODE((destination / relative).stat().st_mode), 0o755)
            self.assertEqual((destination / "version.txt").read_text(), installer.VERSION + "\n")
            self.assertEqual(json.loads((destination / "portable-update.json").read_bytes()), {
                "format": 1,
                "product": "Bardwidth",
                "distribution": "portable-linux-x64",
                "version": installer.VERSION,
            })
            self.assertEqual(desktop.read_text(), installer.desktop_entry(destination / "Bardwidth"))
            self.assertEqual(stat.S_IMODE(desktop.stat().st_mode), 0o644)
            self.assertEqual(library.read_bytes(), b"disposable library preservation check")


if __name__ == "__main__":
    unittest.main()
