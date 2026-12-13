#!/usr/bin/env python3
"""Bardwidth v0.18.0 | Verified portable Linux installation for the current account."""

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


VERSION = "0.18.0"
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
MODEL_HASHES = {
    "vision/text-detection.onnx": "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
    "vision/text-recognition.onnx": "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
}


class InstallError(Exception):
    pass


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
    for relative, expected_digest in MODEL_HASHES.items():
        digest = hashlib.sha256()
        with (target / relative).open("rb") as source:
            for data in iter(lambda: source.read(64 * 1024), b""):
                digest.update(data)
        if digest.hexdigest() != expected_digest:
            raise InstallError("A bundled recognition model failed verification.")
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
        raise InstallError(
            f"{destination} already exists. No files were replaced. "
            "Use Settings > App updates in that installation."
        )
    if os.path.lexists(desktop):
        raise InstallError(f"The desktop launcher already exists: {desktop}. No files were replaced.")
    if desktop.is_relative_to(destination):
        raise InstallError("XDG_DATA_HOME must be separate from the application folder.")


def desktop_entry(executable):
    value = str(executable)
    if any(ord(char) < 32 or ord(char) == 127 or char in "=%" for char in value):
        raise InstallError("The application path contains characters unsupported by a desktop launcher.")
    # Desktop Entry quoting is applied after the general string escape rules.
    quoted = "".join("\\" + char if char in '\\"`$' else char for char in value)
    quoted = quoted.replace("\\", "\\\\")
    return (
        "[Desktop Entry]\nType=Application\nName=Bardwidth\n"
        "Comment=Play music that follows your game\n"
        f'Exec="{quoted}"\n'
        "Icon=audio-x-generic\nCategories=AudioVideo;Audio;Player;\n"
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
    launcher = desktop_entry(destination / "Bardwidth")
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
    argparse.ArgumentParser(
        description="Install the latest verified Bardwidth portable release and a desktop launcher for this account."
    ).parse_args()
    if sys.version_info < (3, 9):
        raise InstallError("The portable installer requires Python 3.9 or newer.")
    if sys.platform != "linux" or platform.machine().lower() not in ("x86_64", "amd64"):
        raise InstallError("This installer requires a 64-bit Intel or AMD Linux desktop.")
    if os.geteuid() == 0:
        raise InstallError("Run this installer as your normal desktop account without sudo.")
    libc = os.confstr("CS_GNU_LIBC_VERSION") or ""
    match = re.fullmatch(r"glibc ([0-9]+)\.([0-9]+)", libc)
    if not match or tuple(map(int, match.groups())) < (2, 35):
        raise InstallError("Bardwidth requires glibc 2.35 or newer.")
    home = Path.home().absolute()
    destination = home / ".local" / "opt" / "Bardwidth"
    data_home = Path(os.environ.get("XDG_DATA_HOME") or home / ".local" / "share")
    desktop = data_home / "applications" / "bardwidth-portable.desktop"
    check_fresh_paths(destination, desktop)
    check_user_directory(destination.parent, home)
    check_user_directory(desktop.parent, home)
    print("Checking the latest official Bardwidth release…", flush=True)
    release = latest_release()
    print(f"Downloading Bardwidth {release[0]} and verifying its SHA-256 checksum…", flush=True)
    with tempfile.TemporaryDirectory(prefix="bardwidth-download-") as temporary:
        archive = Path(temporary) / ARCHIVE_NAME
        download_release(release, archive)
        install_archive(archive, release[0], destination, desktop, home)
    print(f"Installed Bardwidth {release[0]} in {destination}.")
    print("Open Bardwidth from your application menu. Future updates are under Settings > App updates.")


if __name__ == "__main__":
    try:
        main()
    except (InstallError, OSError, ValueError, tarfile.TarError, urllib.error.URLError) as error:
        print(f"Bardwidth installer: {error}", file=sys.stderr)
        sys.exit(1)
