#!/usr/bin/env python3
"""Bardwidth v2.0.2 | Portable archive and explicit package migration safety."""

import copy
import gzip
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import stat
import tarfile
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("portable_installer", Path(__file__).with_name("install-portable.py"))
installer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(installer)


class PortableInstallTests(unittest.TestCase):
    def test_public_version_keeps_historical_versions_and_three_part_markers(self):
        for version in ("0.25.0", "1.0.1", "2.0.1"):
            self.assertEqual(installer.public_version(version), version)
        for version in ("2.0.2", "2.0.10", "2.1.0", "3.0.0"):
            self.assertEqual(installer.public_version(version), version + ".0")
            with self.assertRaises(installer.InstallError):
                installer.model_pins(version + ".0")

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
        self.recognizers = {
            (0, 18): self.files["vision/text-recognition.onnx"],
            (0, 19): b"fixture newer recognition",
            (0, 20): b"fixture newer recognition",
            (0, 21): b"fixture newer recognition",
            (0, 22): b"fixture newer recognition",
            (0, 23): b"fixture newer recognition",
            (0, 24): b"fixture newer recognition",
            (0, 25): b"fixture newer recognition",
            (1, 0): b"fixture newer recognition",
            (2, 0): b"fixture newer recognition",
        }
        model_pins = {
            version: {
                "vision/text-detection.onnx": (
                    len(self.files["vision/text-detection.onnx"]),
                    hashlib.sha256(self.files["vision/text-detection.onnx"]).hexdigest(),
                ),
                "vision/text-recognition.onnx": (len(content), hashlib.sha256(content).hexdigest()),
            }
            for version, content in self.recognizers.items()
        }
        self.model_patch = patch.object(installer, "MODEL_PINS", model_pins)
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

    def versioned_files(self, version, recognizer_version):
        marker = json.loads(self.files["portable-update.json"])
        marker["version"] = version
        return self.files | {
            "version.txt": (version + "\n").encode(),
            "portable-update.json": json.dumps(marker).encode(),
            "vision/text-recognition.onnx": self.recognizers[recognizer_version],
        }

    def package(self, location="usr/lib/bardwidth"):
        system = self.home / "system"
        wrapper = (
            b'#!/bin/sh\nexec /usr/lib/bardwidth/Bardwidth "$@"\n'
            if location == "usr/lib/bardwidth"
            else b'#!/bin/sh\nexec "/usr/libexec/bardwidth/Bardwidth" "$@"\n'
        )
        files = {
            "usr/share/applications/bardwidth.desktop": installer.PACKAGE_DESKTOP,
            "usr/bin/bardwidth": wrapper,
            f"{location}/Bardwidth": self.files["Bardwidth"],
            f"{location}/bardwidth-bin": self.files["bardwidth-bin"],
            "etc/apt/sources.list.d/bardwidth.list": b"the existing signed package feed",
            "etc/apt/keyrings/bardwidth.asc": b"the existing trusted public key",
        }
        for relative, content in files.items():
            path = system / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
        return system

    @staticmethod
    def tree_bytes(directory):
        return {str(path.relative_to(directory)): path.read_bytes() for path in directory.rglob("*") if path.is_file()}

    def prepare_migration(self, system):
        return installer.prepare_package_migration(self.destination, self.desktop, self.home, system, os.geteuid())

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

    def test_reviewed_release_families_install_and_migrate_with_their_own_model_pins(self):
        system = self.package()
        for version, family in (
            ("0.18.0", (0, 18)), ("0.19.0", (0, 19)), ("0.20.0", (0, 20)), ("0.21.0", (0, 21)),
            ("0.22.0", (0, 22)), ("0.23.0", (0, 23)), ("0.24.0", (0, 24)), ("0.25.0", (0, 25)),
            ("1.0.0", (1, 0)), ("1.0.1", (1, 0)), ("2.0.2", (2, 0)),
        ):
            with self.subTest(version=version):
                destination = self.home / version / "app"
                desktop = self.home / version / "applications" / "bardwidth-portable.desktop"
                files = self.versioned_files(version, family)
                archive = self.archive(files, name=f"{version}.tar.gz")
                installer.install_archive(archive, version, destination, desktop, self.home)
                original = self.tree_bytes(destination)
                target, source = installer.prepare_package_migration(destination, desktop, self.home, system, os.geteuid())
                self.assertEqual(source, desktop)
                installer.move_generated_launcher(source, target, destination, self.home)
                self.assertEqual(self.tree_bytes(destination), original)
                self.assertEqual((destination / "vision/text-recognition.onnx").read_bytes(), self.recognizers[family])
                self.assertEqual(target.read_text(), installer.desktop_entry(destination / "Bardwidth", legacy=True))

    def test_icon_for_new_install_and_compatibility_with_previous_package_launcher(self):
        system = self.package()
        packaged = Path(__file__).with_name("bardwidth.desktop").read_text().encode()
        self.assertEqual(packaged, installer.PACKAGE_DESKTOP)
        self.assertIn(b"\nIcon=bardwidth\n", packaged)
        (system / "usr/share/applications/bardwidth.desktop").write_bytes(installer.LEGACY_PACKAGE_DESKTOP)
        files = self.versioned_files("2.0.3", (2, 0))
        with self.assertRaisesRegex(installer.InstallError, "launcher icon"):
            installer.install_archive(self.archive(files), "2.0.3", self.destination, self.desktop, self.home)
        files[installer.ICON] = b"test icon"
        installer.install_archive(self.archive(files), "2.0.3", self.destination, self.desktop, self.home)
        self.assertIn(f"\nIcon={self.destination / installer.ICON}\n", self.desktop.read_text())
        self.assertEqual((self.destination / installer.ICON).read_bytes(), b"test icon")
        self.assertEqual(self.prepare_migration(system)[1], self.desktop)

    def test_rejects_cross_version_models_and_unknown_versions_before_publication(self):
        for version, family in (
            ("0.18.0", (0, 19)),
            ("0.19.0", (0, 18)),
            ("0.20.0", (0, 18)),
            ("0.21.0", (0, 18)),
            ("0.22.0", (0, 18)),
            ("0.23.0", (0, 18)),
            ("0.24.0", (0, 18)),
            ("0.25.0", (0, 18)),
            ("0.26.0", (0, 19)),
            ("1.0.0", (0, 18)),
            ("1.0.1", (0, 18)),
            ("1.1.0", (1, 0)),
            ("2.0.2", (0, 18)),
            ("2.1.0", (2, 0)),
        ):
            with self.subTest(version=version, models=family):
                archive = self.archive(self.versioned_files(version, family), name=f"mismatched-{version}.tar.gz")
                with self.assertRaises(installer.InstallError):
                    installer.install_archive(archive, version, self.destination, self.desktop, self.home)
                self.assertFalse(self.destination.exists())
                self.assertFalse(self.desktop.exists())

    def test_migration_preserves_installed_files_when_version_and_models_disagree(self):
        system = self.package()
        self.install(self.archive())
        for version in ("0.19.0", "0.20.0", "0.21.0", "0.22.0", "0.23.0", "0.24.0", "0.25.0",
                        "1.0.0", "1.0.1", "2.0.2"):
            with self.subTest(version=version):
                files = self.versioned_files(version, (0, 18))
                for name in ("version.txt", "portable-update.json"):
                    (self.destination / name).write_bytes(files[name])
                original = self.tree_bytes(self.destination)
                launcher = self.desktop.read_bytes()
                with self.assertRaises(installer.InstallError):
                    self.prepare_migration(system)
                self.assertEqual(self.tree_bytes(self.destination), original)
                self.assertEqual(self.desktop.read_bytes(), launcher)
                self.assertFalse(self.desktop.with_name("bardwidth.desktop").exists())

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
        for tag in ("v0.18.0", "v0.19.0", "v0.20.0", "v0.21.0", "v0.22.0", "v0.23.0", "v0.24.0",
                    "v0.25.0", "v0.26.0", "v1.0.0", "v1.0.1", "v1.1.0", "v2.0.2", "v2.1.0"):
            metadata = copy.deepcopy(good)
            metadata["tag_name"] = tag
            metadata["assets"][0]["browser_download_url"] = good["assets"][0]["browser_download_url"].replace("v0.18.0", tag)
            with self.subTest(tag=tag), patch.object(installer, "open_https", return_value=io.BytesIO(json.dumps(metadata).encode())):
                if tag in ("v0.26.0", "v1.1.0", "v2.1.0"):
                    with self.assertRaisesRegex(installer.InstallError, "no reviewed model pins"):
                        installer.latest_release()
                else:
                    self.assertEqual(installer.latest_release()[0], tag[1:])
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

    def test_fresh_package_migration_and_reversal_preserve_package_trust_and_library(self):
        system = self.package()
        original_system = self.tree_bytes(system)
        library = self.home / ".local/state/Bardwidth/library.json"
        library.parent.mkdir(parents=True)
        library.write_bytes(b"the existing queue, profiles and appearance")
        desktop, source = self.prepare_migration(system)
        self.assertIsNone(source)
        installer.install_archive(self.archive(), "0.18.0", self.destination, desktop, self.home)
        installed = self.tree_bytes(self.destination)
        self.assertEqual(desktop.name, "bardwidth.desktop")
        self.assertFalse(self.desktop.exists())
        backup = installer.restore_package_launcher(self.destination, self.desktop, self.home, system, os.geteuid())
        self.assertFalse(desktop.exists())
        self.assertFalse(backup.name.endswith(".desktop"))
        self.assertEqual(backup.read_text(), installer.desktop_entry(self.destination / "Bardwidth", legacy=True))
        selected_desktop, selected_source = self.prepare_migration(system)
        self.assertEqual(selected_source, backup)
        installer.move_generated_launcher(selected_source, selected_desktop, self.destination, self.home)
        self.assertTrue(desktop.is_file())
        self.assertFalse(backup.exists())
        self.assertEqual(self.tree_bytes(self.destination), installed)
        self.assertEqual(self.tree_bytes(system), original_system)
        self.assertEqual(library.read_bytes(), b"the existing queue, profiles and appearance")

    def test_existing_portable_migration_only_moves_its_generated_launcher(self):
        system = self.package("usr/libexec/bardwidth")
        self.install(self.archive())
        original_application = self.tree_bytes(self.destination)
        original_system = self.tree_bytes(system)
        original_launcher = self.desktop.read_bytes()
        desktop, source = self.prepare_migration(system)
        self.assertEqual(source, self.desktop)
        installer.move_generated_launcher(source, desktop, self.destination, self.home)
        self.assertEqual(desktop.read_bytes(), original_launcher)
        self.assertFalse(self.desktop.exists())
        self.assertEqual(self.tree_bytes(self.destination), original_application)
        self.assertEqual(self.tree_bytes(system), original_system)

    def test_migration_preserves_custom_launchers_and_restore_collisions(self):
        system = self.package()
        self.install(self.archive())
        generated = self.desktop.read_bytes()
        self.desktop.write_bytes(b"a customized portable launcher")
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        self.assertEqual(self.desktop.read_bytes(), b"a customized portable launcher")
        self.desktop.write_bytes(generated)
        desktop = self.desktop.with_name("bardwidth.desktop")
        desktop.write_bytes(b"a customized user package launcher")
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        self.assertEqual(desktop.read_bytes(), b"a customized user package launcher")
        desktop.unlink()
        target, source = self.prepare_migration(system)
        installer.move_generated_launcher(source, target, self.destination, self.home)
        backup = desktop.with_name("bardwidth.desktop.portable-backup")
        backup.write_bytes(b"a preexisting backup")
        with self.assertRaises(FileExistsError):
            installer.restore_package_launcher(self.destination, self.desktop, self.home, system, os.geteuid())
        self.assertEqual(backup.read_bytes(), b"a preexisting backup")
        self.assertEqual(desktop.read_bytes(), generated)

    def test_migration_rejects_unsafe_or_incomplete_existing_portable_copy(self):
        system = self.package()
        self.install(self.archive())
        expected_launcher = self.desktop.read_bytes()
        model = self.destination / "vision/text-detection.onnx"
        model.write_bytes(b"unverified recognition model")
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        model.write_bytes(self.files["vision/text-detection.onnx"])
        executable = self.destination / "bardwidth-bin"
        executable.unlink()
        foreign = self.home / "foreign-executable"
        foreign.write_bytes(self.files["bardwidth-bin"])
        executable.symlink_to(foreign)
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        executable.unlink()
        executable.write_bytes(self.files["bardwidth-bin"])
        executable.chmod(0o755)
        self.destination.chmod(0o777)
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        self.destination.chmod(0o755)
        (self.destination / "README.md").unlink()
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        self.assertEqual(self.desktop.read_bytes(), expected_launcher)
        self.assertFalse(self.desktop.with_name("bardwidth.desktop").exists())
        self.assertEqual(foreign.read_bytes(), self.files["bardwidth-bin"])

    def test_migration_rejects_custom_system_layout_without_changing_it(self):
        system = self.package()
        package_desktop = system / "usr/share/applications/bardwidth.desktop"
        package_desktop.write_bytes(b"a customized system launcher")
        before = self.tree_bytes(system)
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        self.assertEqual(self.tree_bytes(system), before)
        self.assertFalse(self.destination.exists())
        package_desktop.write_bytes(installer.PACKAGE_DESKTOP)
        wrapper = system / "usr/bin/bardwidth"
        wrapper.chmod(0o666)
        with self.assertRaises(installer.InstallError):
            self.prepare_migration(system)
        self.assertEqual(stat.S_IMODE(wrapper.stat().st_mode), 0o666)
        self.assertFalse(self.desktop.exists())

    def test_older_install_collision_explains_fresh_install_recovery(self):
        self.destination.mkdir(parents=True)
        old_executable = self.destination / "bardwidth-bin"
        old_executable.write_bytes(b"old app without native update controls")
        with self.assertRaisesRegex(installer.InstallError, "older release.*close Bardwidth.*backup names"):
            self.install(self.archive())
        self.assertEqual(old_executable.read_bytes(), b"old app without native update controls")
        self.assertFalse(self.desktop.exists())


class ModelManifestTests(unittest.TestCase):
    def test_current_packaging_and_reproduction_match_installer_model_pins(self):
        root = Path(__file__).resolve().parents[1]
        manifest = json.loads((root / "windows/store-assets.json").read_text())
        assets = {asset["file"]: asset for asset in manifest["assets"] if asset["kind"] == "model"}
        self.assertEqual(set(assets), {"text-detection.onnx", "text-recognition.onnx"})
        application = re.search(r'^version = "([^"]+)"$', (root / "Cargo.toml").read_text(), re.MULTILINE).group(1)
        self.assertEqual((manifest["version"], installer.VERSION), (application, application))
        expected = installer.model_pins(manifest["version"])
        self.assertEqual({"vision/" + name: (asset["bytes"], asset["sha256"]) for name, asset in assets.items()}, expected)
        spec = importlib.util.spec_from_file_location("gameplay_fetch", root / "tools/gameplay/fetch.py")
        fetcher = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(fetcher)
        self.assertEqual(fetcher.MODELS, {name: asset["sha256"] for name, asset in assets.items()})
        self.assertEqual(fetcher.MODEL_URLS, {name: asset["url"] for name, asset in assets.items()})
        self.assertEqual(installer.model_pins("0.18.0")["vision/text-recognition.onnx"], (
            9_713_177, "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
        ))
        self.assertEqual(installer.model_pins("0.20.0"), installer.model_pins("0.19.0"))
        self.assertEqual(installer.model_pins("0.20.1"), installer.model_pins("0.20.0"))
        self.assertEqual(installer.model_pins("0.21.0"), installer.model_pins("0.20.0"))
        self.assertEqual(installer.model_pins("0.22.0"), installer.model_pins("0.21.0"))
        self.assertEqual(installer.model_pins("0.23.0"), installer.model_pins("0.22.0"))
        self.assertEqual(installer.model_pins("0.24.0"), installer.model_pins("0.23.0"))
        self.assertEqual(installer.model_pins("0.25.0"), installer.model_pins("0.24.0"))
        self.assertEqual(installer.model_pins("1.0.0"), installer.model_pins("0.25.0"))
        self.assertEqual(installer.model_pins("1.0.1"), installer.model_pins("1.0.0"))
        self.assertEqual(installer.model_pins("2.0.2"), installer.model_pins("1.0.1"))
        self.assertEqual(installer.model_pins(installer.VERSION), installer.model_pins("2.0.2"))

    def test_embedded_model_matches_the_pinned_source_asset(self):
        root = Path(__file__).resolve().parents[1]
        manifest = json.loads((root / "windows/store-assets.json").read_text())
        self.assertEqual(len(manifest["embedded_models"]), 1)
        model = manifest["embedded_models"][0]
        self.assertEqual(model["file"], "assets/models/en-ppocrv5-rec.onnx")
        path = root / model["file"]
        self.assertFalse(path.is_symlink())
        with path.open("rb") as source:
            installer.verify_model(source, (model["bytes"], model["sha256"]))


@unittest.skipUnless(os.environ.get("BARDWIDTH_TEST_LINUX_ARCHIVE"), "Set BARDWIDTH_TEST_LINUX_ARCHIVE to check the built portable release.")
class BuiltPortableArchiveTests(unittest.TestCase):
    def test_built_archive_installs_native_layout_and_desktop_entry(self):
        archive = Path(os.environ["BARDWIDTH_TEST_LINUX_ARCHIVE"]).resolve(strict=True)
        version = os.environ.get("BARDWIDTH_TEST_LINUX_VERSION", installer.VERSION)
        with tempfile.TemporaryDirectory(prefix="bardwidth-package-test-") as temporary:
            home = Path(temporary)
            destination = home / ".local" / "opt" / "Bardwidth"
            desktop = home / ".local" / "share" / "applications" / "bardwidth-portable.desktop"
            library = home / ".local" / "share" / "Bardwidth" / "library.json"
            library.parent.mkdir(parents=True)
            library.write_bytes(b"disposable library preservation check")
            installer.install_archive(archive, version, destination, desktop, home)
            for relative in installer.FILE_LIMITS:
                self.assertTrue((destination / relative).is_file(), relative)
            for relative in ("Bardwidth", "bardwidth-bin"):
                self.assertEqual(stat.S_IMODE((destination / relative).stat().st_mode), 0o755)
            self.assertEqual((destination / "version.txt").read_text(), version + "\n")
            self.assertEqual(json.loads((destination / "portable-update.json").read_bytes()), {
                "format": 1,
                "product": "Bardwidth",
                "distribution": "portable-linux-x64",
                "version": version,
            })
            legacy = tuple(map(int, version.split("."))) < (2, 0, 3)
            self.assertEqual(desktop.read_text(), installer.desktop_entry(destination / "Bardwidth", legacy=legacy))
            if not legacy:
                canonical = Path(__file__).resolve().parents[1] / "assets/branding/bardwidth-256.png"
                self.assertEqual((destination / installer.ICON).read_bytes(), canonical.read_bytes())
                self.assertIn(f"\nIcon={destination / installer.ICON}\n", desktop.read_text())
            self.assertEqual(stat.S_IMODE(desktop.stat().st_mode), 0o644)
            self.assertEqual(library.read_bytes(), b"disposable library preservation check")


if __name__ == "__main__":
    unittest.main()
