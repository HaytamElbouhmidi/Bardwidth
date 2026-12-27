#!/usr/bin/env python3
"""Bardwidth v2.0.3 | Verified portable installation and explicit package migration."""

import argparse
import ctypes
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import stat
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request


VERSION = "2.0.3"
REPOSITORY = "HaytamElbouhmidi/Bardwidth"
RELEASE_API = f"https://api.github.com/repos/{REPOSITORY}/releases/latest"
ARCHIVE_NAME = "Bardwidth-Linux-x64.tar.gz"
ARCHIVE_ROOT = "Bardwidth-Linux-x64"
MIB = 1024 * 1024
MAX_ARCHIVE = 256 * MIB
MAX_EXPANDED = 384 * MIB
MAX_FILES = 256
FILE_LIMITS = {
    "bardwidth-bin": 128 * MIB,
    "Bardwidth": 16 * 1024,
    "README.md": MIB,
    "LICENSE": MIB,
    "THIRD-PARTY-NOTICES.md": MIB,
    "version.txt": 1024,
    "portable-update.json": 1024,
    "vision/text-detection.onnx": 96 * MIB,
    "vision/text-recognition.onnx": 96 * MIB,
}
MODEL_PINS = {
    (0, 18): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (9_713_177, "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5"),
    },
    (0, 19): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (0, 20): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (0, 21): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (0, 22): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (0, 23): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (0, 24): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (0, 25): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (1, 0): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
    (2, 0): {
        "vision/text-detection.onnx": (2_499_479, "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"),
        "vision/text-recognition.onnx": (4_462_639, "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6"),
    },
}
PACKAGE_DESKTOP = (
    "[Desktop Entry]\nType=Application\nName=Bardwidth\n"
    "Comment=Play music that follows your game\nExec=bardwidth\nIcon=bardwidth\n"
    "Categories=AudioVideo;Audio;Player;\nStartupNotify=true\nTerminal=false\n"
).encode("utf-8")
LEGACY_PACKAGE_DESKTOP = PACKAGE_DESKTOP.replace(b"Icon=bardwidth\n", b"")
ICON = "docs/bardwidth.png"


class InstallError(Exception):
    pass


def public_version(version):
    """Display the four-part package version while preserving the signed marker."""
    return version + ".0" if tuple(map(int, version.split("."))) >= (2, 0, 2) else version


def model_pins(version):
    if not isinstance(version, str) or re.fullmatch(r"(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})", version) is None:
        raise InstallError("The portable release version is invalid.")
    pins = MODEL_PINS.get(tuple(map(int, version.split(".")))[:2])
    if pins is None:
        raise InstallError(
            f"This installer has no reviewed model pins for Bardwidth {public_version(version)}. "
            "Download the current portable installer from the official Bardwidth repository."
        )
    return pins


def verify_model(source, pin):
    expected_size, expected_digest = pin
    if os.fstat(source.fileno()).st_size != expected_size:
        raise InstallError("A bundled recognition model has an unexpected size.")
    total = 0
    digest = hashlib.sha256()
    while data := source.read(min(64 * 1024, expected_size - total + 1)):
        total += len(data)
        if total > expected_size:
            raise InstallError("A bundled recognition model exceeds its expected size.")
        digest.update(data)
    if total != expected_size or digest.hexdigest() != expected_digest:
        raise InstallError("A bundled recognition model failed verification.")


def strict_json(data):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise InstallError("Release metadata contains duplicate fields.")
            result[key] = value
        return result

    return json.loads(data, object_pairs_hook=unique)


class VerifiedRedirect(urllib.request.HTTPRedirectHandler):
    def __init__(self, hosts):
        super().__init__()
        self.hosts = hosts

    def redirect_request(self, request, response, code, message, headers, url):
        parsed = urllib.parse.urlsplit(url)
        if (
            parsed.scheme != "https"
            or parsed.hostname not in self.hosts
            or parsed.username is not None
            or parsed.password is not None
            or parsed.port not in (None, 443)
            or parsed.fragment
        ):
            raise InstallError("The release download redirected outside the trusted HTTPS hosts.")
        return super().redirect_request(request, response, code, message, headers, url)


def open_https(url, hosts):
    request = urllib.request.Request(
        url,
        headers={
            "User-Agent": f"Bardwidth/{VERSION}",
            "Accept": "application/vnd.github+json" if url == RELEASE_API else "application/octet-stream",
        },
    )
    return urllib.request.build_opener(VerifiedRedirect(hosts)).open(request, timeout=30)


def latest_release():
    with open_https(RELEASE_API, {"api.github.com"}) as response:
        raw = response.read(MIB + 1)
    if len(raw) > MIB:
        raise InstallError("The release metadata is unexpectedly large.")
    metadata = strict_json(raw)
    if not isinstance(metadata, dict):
        raise InstallError("The release metadata is invalid.")
    tag = metadata.get("tag_name", "")
    if (
        not isinstance(tag, str)
        or re.fullmatch(r"v[0-9]{1,6}\.[0-9]{1,6}\.[0-9]{1,6}", tag) is None
        or metadata.get("draft") is not False
        or metadata.get("prerelease") is not False
    ):
        raise InstallError("GitHub did not return a stable Bardwidth release.")
    version = tag[1:]
    components = version.split(".")
    if any(component != str(int(component)) for component in components):
        raise InstallError("The release version contains unexpected leading zeros.")
    if tuple(map(int, components)) < (0, 18, 0):
        raise InstallError("The verified portable installer requires Bardwidth v0.18.0 or newer.")
    model_pins(version)
    assets = metadata.get("assets")
    if not isinstance(assets, list):
        raise InstallError("The release asset list is missing.")
    matches = [asset for asset in assets if isinstance(asset, dict) and asset.get("name") == ARCHIVE_NAME]
    if len(matches) != 1:
        raise InstallError("The release must contain exactly one portable Linux archive.")
    asset = matches[0]
    expected_url = f"https://github.com/{REPOSITORY}/releases/download/{tag}/{ARCHIVE_NAME}"
    size = asset.get("size")
    digest = asset.get("digest", "")
    if asset.get("browser_download_url") != expected_url:
        raise InstallError("The Linux archive does not belong to the expected release.")
    if type(size) is not int or not 0 < size <= MAX_ARCHIVE:
        raise InstallError("The Linux archive has an unsupported size.")
    if not isinstance(digest, str) or re.fullmatch(r"sha256:[0-9a-fA-F]{64}", digest) is None:
        raise InstallError("The Linux archive has no valid published SHA-256 checksum.")
    return version, expected_url, size, digest[7:].lower()


def download_release(release, destination):
    _, url, expected_size, expected_digest = release
    hosts = {"github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"}
    total = 0
    digest = hashlib.sha256()
    started = time.monotonic()
    with open_https(url, hosts) as response, destination.open("xb") as output:
        while True:
            if time.monotonic() - started > 300:
                raise InstallError("The release download exceeded its time limit. Run the installer again.")
            data = response.read(min(64 * 1024, expected_size - total + 1))
            if not data:
                break
            total += len(data)
            if total > expected_size:
                raise InstallError("The release archive exceeds its published size.")
            digest.update(data)
            output.write(data)
    if total != expected_size or digest.hexdigest() != expected_digest:
        raise InstallError("The release archive did not pass its size and SHA-256 checks.")


class BoundedTarReader:
    def __init__(self, stream):
        self.stream = stream
        self.remaining = MAX_EXPANDED + MIB

    def read(self, size=-1):
        if size < 0:
            size = self.remaining + 1
        data = self.stream.read(min(size, self.remaining + 1))
        self.remaining -= len(data)
        if self.remaining < 0:
            raise InstallError("The expanded release archive exceeds its size limit.")
        return data


def sync_directory(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(descriptor)
    finally:
        os.close(descriptor)


def extract_release(archive, target, version):
    pins = model_pins(version)
    if archive.stat().st_size > MAX_ARCHIVE:
        raise InstallError("The release archive exceeds its size limit.")
    target.mkdir(mode=0o700)
    seen = set()
    files = set()
    total = 0
    with gzip.open(archive, "rb") as compressed:
        with tarfile.open(fileobj=BoundedTarReader(compressed), mode="r|") as image:
            for index, entry in enumerate(image):
                if index >= MAX_FILES + 3:
                    raise InstallError("The release archive contains too many entries.")
                name = entry.name.rstrip("/") if entry.isdir() else entry.name
                if (
                    name in seen
                    or "\\" in name
                    or any(part in ("", ".", "..") for part in name.split("/"))
                    or entry.pax_headers
                    or entry.sparse is not None
                ):
                    raise InstallError("The release archive contains an unsafe or repeated path.")
                seen.add(name)
                if entry.isdir():
                    if name not in (ARCHIVE_ROOT, f"{ARCHIVE_ROOT}/docs", f"{ARCHIVE_ROOT}/vision") or entry.size:
                        raise InstallError("The release archive contains an unexpected directory.")
                    continue
                if not entry.isfile() or not name.startswith(ARCHIVE_ROOT + "/"):
                    raise InstallError("The release archive contains a link, special file or unexpected path.")
                relative = name[len(ARCHIVE_ROOT) + 1:]
                limit = FILE_LIMITS.get(relative)
                if limit is None:
                    if re.fullmatch(r"docs/[A-Za-z0-9_-][A-Za-z0-9._-]*\.(md|png)", relative) is None:
                        raise InstallError(f"The release archive contains an unexpected file: {relative}")
                    limit = 8 * MIB if relative.endswith(".png") else MIB
                total += entry.size
                if not 0 < entry.size <= limit or total > MAX_EXPANDED or len(files) >= MAX_FILES:
                    raise InstallError("The release archive contains oversized or empty files.")
                files.add(relative)
                destination = target / relative
                destination.parent.mkdir(mode=0o755, exist_ok=True)
                with image.extractfile(entry) as source, destination.open("xb") as output:
                    remaining = entry.size
                    while remaining:
                        data = source.read(min(64 * 1024, remaining))
                        if not data:
                            raise InstallError("The release archive is truncated.")
                        output.write(data)
                        remaining -= len(data)
                    output.flush()
                    os.fchmod(output.fileno(), 0o755 if relative in ("Bardwidth", "bardwidth-bin") else 0o644)
                    os.fsync(output.fileno())
            padding = 0
            while True:
                data = image.fileobj.read(64 * 1024)
                if not data:
                    break
                padding += len(data)
                if padding > MIB or any(data):
                    raise InstallError("The release archive contains trailing data or excessive padding.")
    if not FILE_LIMITS.keys() <= files:
        raise InstallError("The release archive is missing required application files.")
    if tuple(map(int, version.split("."))) >= (2, 0, 3) and ICON not in files:
        raise InstallError("The release archive is missing the Bardwidth launcher icon.")
    expected = {
        "format": 1,
        "product": "Bardwidth",
        "distribution": "portable-linux-x64",
        "version": version,
    }
    marker = strict_json((target / "portable-update.json").read_bytes())
    if not isinstance(marker, dict) or type(marker.get("format")) is not int or marker != expected:
        raise InstallError("The portable update marker does not match the release.")
    if (target / "version.txt").read_bytes() != (version + "\n").encode("ascii"):
        raise InstallError("The application version does not match the release.")
    with (target / "bardwidth-bin").open("rb") as executable:
        header = executable.read(64)
    if (
        len(header) != 64
        or header[:7] != b"\x7fELF\x02\x01\x01"
        or int.from_bytes(header[16:18], "little") not in (2, 3)
        or header[18:20] != b"\x3e\x00"
    ):
        raise InstallError("The portable executable is not a Linux x86-64 ELF binary.")
    launcher = (target / "Bardwidth").read_bytes()
    if not launcher.startswith(b"#!/bin/sh\n") or b"bardwidth-bin" not in launcher:
        raise InstallError("The portable launcher has an unexpected format.")
    for relative, pin in pins.items():
        with (target / relative).open("rb") as source:
            verify_model(source, pin)
    target.chmod(0o755)
    for directory in (target / "docs", target / "vision", target):
        if directory.is_dir():
            sync_directory(directory)


def check_user_directory(path, home, create=False):
    if not path.is_absolute() or ".." in path.parts or not path.is_relative_to(home):
        raise InstallError("The installer only writes inside your home folder.")
    for ancestor in reversed(home.parents):
        if ancestor.is_symlink():
            raise InstallError("The installation path cannot contain symbolic links.")
    current = home
    for part in (None, *path.relative_to(home).parts):
        if part is not None:
            current /= part
        created = False
        if create:
            try:
                current.mkdir(mode=0o700)
                created = True
            except FileExistsError:
                pass
        try:
            info = current.lstat()
        except FileNotFoundError:
            continue
        if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o022:
            raise InstallError(f"Use a directory owned by your account without shared write access: {current}")
        if created:
            sync_directory(current)
            sync_directory(current.parent)


def check_fresh_paths(destination, desktop):
    if os.path.lexists(destination):
        raise InstallError(existing_installation_help(destination, desktop))
    if os.path.lexists(desktop):
        raise InstallError(f"The desktop launcher already exists: {desktop}. No files were replaced.")
    if desktop.is_relative_to(destination):
        raise InstallError("XDG_DATA_HOME must be separate from the application folder.")


def existing_installation_help(destination, desktop):
    return (
        f"{destination} already exists. No files were replaced. "
        "For a supported portable release from v0.18.0, use Settings > Updates, or App updates before v0.21.0. "
        "For an older release or an incomplete installation, close Bardwidth, move this application "
        f"folder and its launcher at {desktop} to separate backup names, then run this installer again. "
        "Keep your saved library and preferences in their current location."
    )


def open_owned_file(path, maximum, owner):
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        info = os.fstat(descriptor)
        if (
            not stat.S_ISREG(info.st_mode)
            or info.st_uid != owner
            or info.st_mode & 0o022
            or not 0 < info.st_size <= maximum
        ):
            raise InstallError(f"Expected a bounded regular file with no shared write access: {path}")
        return os.fdopen(descriptor, "rb")
    except BaseException:
        os.close(descriptor)
        raise


def check_managed_package(system_root=Path("/"), owner=0):
    desktop = system_root / "usr/share/applications/bardwidth.desktop"
    wrapper = system_root / "usr/bin/bardwidth"
    with open_owned_file(desktop, 16 * 1024, owner) as source:
        if source.read() not in (PACKAGE_DESKTOP, LEGACY_PACKAGE_DESKTOP):
            raise InstallError("The system Bardwidth launcher is customized. Keep it and review migration manually.")
    with open_owned_file(wrapper, 16 * 1024, owner) as source:
        command = source.read()
    layouts = {
        b'#!/bin/sh\nexec /usr/lib/bardwidth/Bardwidth "$@"\n': "usr/lib/bardwidth",
        b'#!/bin/sh\nexec "/usr/libexec/bardwidth/Bardwidth" "$@"\n': "usr/libexec/bardwidth",
    }
    relative = layouts.get(command)
    if relative is None:
        raise InstallError("The system Bardwidth installation uses a custom path. Keep it and review migration manually.")
    application = system_root / relative
    for directory in (desktop.parent, wrapper.parent, application):
        current = system_root
        for part in (None, *directory.relative_to(system_root).parts):
            if part is not None:
                current /= part
            info = current.lstat()
            if not stat.S_ISDIR(info.st_mode) or info.st_uid != owner or info.st_mode & 0o022:
                raise InstallError(f"The system package path is not an unchanged, protected directory: {current}")
    for name, limit in (("Bardwidth", 16 * 1024), ("bardwidth-bin", 128 * MIB)):
        with open_owned_file(application / name, limit, owner):
            pass


def check_existing_portable(destination, desktop, home):
    try:
        check_user_directory(destination, home)
        check_user_directory(destination / "vision", home)
        with open_owned_file(destination / "version.txt", FILE_LIMITS["version.txt"], os.geteuid()) as source:
            version_bytes = source.read()
        if re.fullmatch(rb"(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})\n", version_bytes) is None:
            raise InstallError("The installed portable version is invalid.")
        version = version_bytes[:-1].decode("ascii")
        if tuple(map(int, version.split("."))) < (0, 18, 0):
            raise InstallError("This older release needs a fresh portable installation.")
        pins = model_pins(version)
        contents = {}
        for relative, limit in FILE_LIMITS.items():
            with open_owned_file(destination / relative, limit, os.geteuid()) as source:
                if relative in pins:
                    verify_model(source, pins[relative])
                elif relative in ("portable-update.json", "version.txt", "Bardwidth"):
                    contents[relative] = source.read()
                elif relative == "bardwidth-bin":
                    contents[relative] = source.read(64)
                if relative in ("Bardwidth", "bardwidth-bin") and not os.fstat(source.fileno()).st_mode & 0o100:
                    raise InstallError("The existing portable application is not executable.")
        if contents["version.txt"] != version_bytes:
            raise InstallError("The installed portable version changed during validation.")
        marker = strict_json(contents["portable-update.json"])
        expected = {"format": 1, "product": "Bardwidth", "distribution": "portable-linux-x64", "version": version}
        if not isinstance(marker, dict) or type(marker.get("format")) is not int or marker != expected:
            raise InstallError("The existing portable marker does not match its version.")
        header = contents["bardwidth-bin"]
        if (
            len(header) != 64
            or header[:7] != b"\x7fELF\x02\x01\x01"
            or int.from_bytes(header[16:18], "little") not in (2, 3)
            or header[18:20] != b"\x3e\x00"
        ):
            raise InstallError("The existing portable executable is not a Linux x86-64 ELF binary.")
        if not contents["Bardwidth"].startswith(b"#!/bin/sh\n") or b"bardwidth-bin" not in contents["Bardwidth"]:
            raise InstallError("The existing portable launcher has an unexpected format.")
    except (OSError, ValueError, InstallError) as error:
        raise InstallError(f"{error} {existing_installation_help(destination, desktop)}") from error


def check_generated_launcher(path, destination):
    with open_owned_file(path, 16 * 1024, os.geteuid()) as source:
        executable = destination / "Bardwidth"
        if source.read() not in (desktop_entry(executable).encode(), desktop_entry(executable, legacy=True).encode()):
            raise InstallError(f"The desktop launcher is customized and was kept: {path}")


def prepare_package_migration(destination, portable_desktop, home, system_root=Path("/"), owner=0):
    check_managed_package(system_root, owner)
    check_user_directory(destination.parent, home)
    check_user_directory(portable_desktop.parent, home)
    desktop = portable_desktop.with_name("bardwidth.desktop")
    backup = desktop.with_name("bardwidth.desktop.portable-backup")
    if desktop.is_relative_to(destination):
        raise InstallError("XDG_DATA_HOME must be separate from the application folder.")
    if os.path.lexists(desktop):
        raise InstallError(
            f"A user launcher already takes precedence over the package: {desktop}. It was kept. "
            "If it already starts the supported portable copy, use Settings > Updates, or App updates before v0.21.0. "
            "Use --restore-package-launcher to reverse an earlier migration."
        )
    sources = [path for path in (portable_desktop, backup) if os.path.lexists(path)]
    if os.path.lexists(destination):
        check_existing_portable(destination, portable_desktop, home)
        if len(sources) != 1:
            raise InstallError("The existing portable copy needs exactly one original generated launcher or migration backup. No files were changed.")
        check_generated_launcher(sources[0], destination)
        return desktop, sources[0]
    if sources:
        raise InstallError(f"An existing portable launcher has no matching application folder: {sources[0]}. It was kept.")
    check_fresh_paths(destination, desktop)
    return desktop, None


def move_generated_launcher(source, target, destination, home):
    check_user_directory(source.parent, home)
    check_user_directory(target.parent, home)
    check_generated_launcher(source, destination)
    rename_fresh(source, target)
    sync_directory(target.parent)


def restore_package_launcher(destination, portable_desktop, home, system_root=Path("/"), owner=0):
    check_managed_package(system_root, owner)
    desktop = portable_desktop.with_name("bardwidth.desktop")
    backup = desktop.with_name("bardwidth.desktop.portable-backup")
    move_generated_launcher(desktop, backup, destination, home)
    return backup


def desktop_entry(executable, *, legacy=False):
    value = str(executable)
    if any(ord(char) < 32 or ord(char) == 127 or char in "=%" for char in value):
        raise InstallError("The application path contains characters unsupported by a desktop launcher.")
    # Desktop Entry quoting is applied after the general string escape rules.
    quoted = "".join("\\" + char if char in '\\"`$' else char for char in value)
    quoted = quoted.replace("\\", "\\\\")
    # Icon is a string, not an Exec command. Spaces are literal and backslashes are escaped once.
    icon = "audio-x-generic" if legacy else str(executable.parent / ICON).replace("\\", "\\\\")
    return (
        "[Desktop Entry]\nType=Application\nName=Bardwidth\n"
        "Comment=Play music that follows your game\n"
        f'Exec="{quoted}"\n'
        f"Icon={icon}\nCategories=AudioVideo;Audio;Player;\n"
        "StartupNotify=true\nTerminal=false\n"
    )


def rename_fresh(source, destination):
    # Linux RENAME_NOREPLACE keeps a directory created during installation intact.
    libc = ctypes.CDLL(None, use_errno=True)
    rename = libc.renameat2
    rename.argtypes = (ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint)
    rename.restype = ctypes.c_int
    if rename(-100, os.fsencode(source), -100, os.fsencode(destination), 1):
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code), str(destination))


def install_archive(archive, version, destination, desktop, home):
    check_fresh_paths(destination, desktop)
    check_user_directory(destination.parent, home, create=True)
    check_user_directory(desktop.parent, home, create=True)
    launcher = desktop_entry(destination / "Bardwidth", legacy=tuple(map(int, version.split("."))) < (2, 0, 3))
    with tempfile.TemporaryDirectory(prefix=".bardwidth-install-", dir=destination.parent) as temporary:
        staged = Path(temporary) / "application"
        extract_release(archive, staged, version)
        check_fresh_paths(destination, desktop)
        rename_fresh(staged, destination)
        sync_directory(destination.parent)
    temporary_entry = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", prefix=".bardwidth-", dir=desktop.parent, delete=False) as output:
            temporary_entry = Path(output.name)
            output.write(launcher)
            output.flush()
            os.fchmod(output.fileno(), 0o644)
            os.fsync(output.fileno())
        os.link(temporary_entry, desktop, follow_symlinks=False)
        sync_directory(desktop.parent)
    except OSError as error:
        raise InstallError(
            f"The verified application is installed at {destination}, but its desktop launcher could not be created. "
            f"Existing launchers were kept. Open {destination / 'Bardwidth'} directly."
        ) from error
    finally:
        if temporary_entry is not None:
            temporary_entry.unlink(missing_ok=True)
            sync_directory(desktop.parent)


def main():
    parser = argparse.ArgumentParser(
        description="Install the latest verified Bardwidth portable release and a desktop launcher for this account."
    )
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--migrate-package", action="store_true", help="Use the portable app for this account's Bardwidth menu entry while retaining the system package.")
    actions.add_argument("--restore-package-launcher", action="store_true", help="Restore the system package's menu entry and keep the portable app in place.")
    arguments = parser.parse_args()
    if sys.version_info < (3, 9):
        raise InstallError("The portable installer requires Python 3.9 or newer.")
    if sys.platform != "linux" or platform.machine().lower() not in ("x86_64", "amd64"):
        raise InstallError("This installer requires a 64-bit Intel or AMD Linux desktop.")
    if os.geteuid() == 0:
        raise InstallError("Run this installer as your normal desktop account without sudo.")
    home = Path.home().absolute()
    destination = home / ".local" / "opt" / "Bardwidth"
    data_home = Path(os.environ.get("XDG_DATA_HOME") or home / ".local" / "share")
    desktop = data_home / "applications" / "bardwidth-portable.desktop"
    if arguments.restore_package_launcher:
        backup = restore_package_launcher(destination, desktop, home)
        print(f"Restored the system package's Bardwidth menu entry. The portable launcher is saved at {backup}.")
        print(f"The portable application remains at {destination}. Run --migrate-package to switch the menu back.")
        return
    libc = os.confstr("CS_GNU_LIBC_VERSION") or ""
    match = re.fullmatch(r"glibc ([0-9]+)\.([0-9]+)", libc)
    if not match or tuple(map(int, match.groups())) < (2, 35):
        raise InstallError("Bardwidth requires glibc 2.35 or newer.")
    if arguments.migrate_package:
        desktop, source = prepare_package_migration(destination, desktop, home)
        if source is not None:
            move_generated_launcher(source, desktop, destination, home)
            print(f"The Bardwidth menu entry now opens the existing portable copy at {destination}.")
            print("Use Settings > Updates for future updates. The system package, repository trust and saved library were kept.")
            print("Run this installer with --restore-package-launcher to restore the package's menu entry.")
            return
        print("Switching this account's Bardwidth menu entry to a verified portable install. The system package and repository trust will stay in place.")
    elif os.path.lexists("/usr/share/applications/bardwidth.desktop"):
        raise InstallError("A system Bardwidth package is installed. Close Bardwidth and run this installer with --migrate-package to explicitly use portable app updates while keeping the package and its trust configuration.")
    check_fresh_paths(destination, desktop)
    check_user_directory(destination.parent, home)
    check_user_directory(desktop.parent, home)
    print("Checking the latest official Bardwidth release…", flush=True)
    release = latest_release()
    display_version = public_version(release[0])
    print(f"Downloading Bardwidth {display_version} and verifying its SHA-256 checksum…", flush=True)
    with tempfile.TemporaryDirectory(prefix="bardwidth-download-") as temporary:
        archive = Path(temporary) / ARCHIVE_NAME
        download_release(release, archive)
        install_archive(archive, release[0], destination, desktop, home)
    print(f"Installed Bardwidth {display_version} in {destination}.")
    print("Open Bardwidth from your application menu. Future updates are under Settings > Updates.")
    if arguments.migrate_package:
        print("The system package, repository trust and saved library were kept. Run this installer with --restore-package-launcher to restore the package's menu entry.")


if __name__ == "__main__":
    try:
        main()
    except (InstallError, OSError, ValueError, tarfile.TarError, urllib.error.URLError) as error:
        print(f"Bardwidth installer: {error}", file=sys.stderr)
        sys.exit(1)
