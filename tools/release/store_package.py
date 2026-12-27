"""Validate a Bardwidth Store build and wrap its original MSIX for Partner Center."""

import hashlib
import io
import json
from pathlib import Path
import re
import stat
import xml.etree.ElementTree as ET
import zipfile
import zlib

if __package__:
    from .resolve import Rejected, require, version
else:
    from resolve import Rejected, require, version


IDENTITY = "HaytamElbouhmidi.Bardwidth"
PUBLISHER = "CN=B702CC28-F095-4F46-B7A0-B45BF683BBD6"
NS = "{http://schemas.microsoft.com/appx/manifest/foundation/windows10}"
MIB = 1024 * 1024
FIRST_ALIGNED_VERSION = (2, 0, 2)


def package_version(tag: str) -> str:
    """Match the release tag, with the historical offset only for archived releases."""
    release = version(tag)
    require(max(release) <= 65535, "Release version exceeds the MSIX range.")
    major, minor, patch = release
    if release <= (1, 0, 1):
        major += 1
    else:
        require(release >= FIRST_ALIGNED_VERSION, "App and Store versions align starting at 2.0.2.")
    return f"{major}.{minor}.{patch}.0"


def _check_path(path, directory=False):
    info = path.lstat()
    expected = stat.S_ISDIR if directory else stat.S_ISREG
    reparse = getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    require(expected(info.st_mode) and not reparse, "Unexpected Store artifact path or link.")


def _read(path, limit):
    _check_path(path)
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    require(0 < len(data) <= limit, "Invalid Store artifact size.")
    return data


def _unique_fields(pairs):
    fields = dict(pairs)
    require(len(fields) == len(pairs), "Duplicate publishing report field.")
    return fields


def _check_manifest(data, expected):
    require(b"<!DOCTYPE" not in data and b"\0" not in data, "Unsupported Store manifest XML.")
    root = ET.fromstring(data.decode("utf-8-sig"))
    identities = root.findall(NS + "Identity")
    apps = root.findall(f"{NS}Applications/{NS}Application")
    require(root.tag == NS + "Package" and len(identities) == len(apps) == 1,
            "Expected a single Store identity and application.")
    identity = identities[0]
    require(identity.get("Name") == IDENTITY and identity.get("Publisher") == PUBLISHER
            and identity.get("ProcessorArchitecture") == "x64" and identity.get("Version") == expected,
            "Store package identity, architecture or version mismatch.")
    require(apps[0].get("Id") == "Bardwidth" and apps[0].get("Executable") == "Bardwidth.exe",
            "Unexpected Store application or executable.")


def _check_msix(data, expected, report):
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        seen = set()
        for item in archive.infolist():
            name = item.orig_filename
            require(name == item.filename and name.casefold() not in seen
                    and not re.search(r'[\\:*?"<>|%\x00-\x1f]', name)
                    and all(part and not part.endswith((" ", ".")) for part in name.split("/"))
                    and stat.S_IFMT(item.external_attr >> 16) in (0, stat.S_IFREG)
                    and item.compress_type in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
                    and not item.flag_bits & 1, "Unsafe or duplicate MSIX entry.")
            seen.add(name.casefold())
        require(0 < archive.getinfo("AppxManifest.xml").file_size <= MIB
                and 0 < archive.getinfo("Bardwidth.exe").file_size <= 128 * MIB,
                "Invalid Store manifest or executable size.")
        manifest = archive.read("AppxManifest.xml")
        _check_manifest(manifest, expected)
        with archive.open("Bardwidth.exe") as executable:
            digest = hashlib.file_digest(executable, "sha256").hexdigest()
        require(report.get("ApplicationSha256") == digest, "Packaged executable digest mismatch.")
        return manifest


def prepare(source: Path, tag: str, destination: Path) -> tuple[str, str]:
    """Create a new single-file upload ZIP. Never extract or execute the supplied app."""
    expected = package_version(tag)
    filename = f"Bardwidth-Store-x64-{expected}.msix"
    try:
        _check_path(source, directory=True)
        entries = {path.name for path in source.iterdir()}
        required = {filename, "publishing-report.json"}
        require(entries in (required, required | {"package"}), "Expected one Store build artifact.")
        report = json.loads(_read(source / "publishing-report.json", MIB), object_pairs_hook=_unique_fields)
        require(isinstance(report, dict) and report.get("ApplicationVersion") == tag[1:]
                and report.get("PackageVersion") == expected and report.get("Package") == filename
                and report.get("IdentityName") == IDENTITY and report.get("Publisher") == PUBLISHER,
                "Publishing report differs from the release or reserved product.")
        # Hash, inspect and submit the same immutable bytes, even if the input path changes.
        data = _read(source / filename, 256 * MIB)
        require(report.get("Sha256") == hashlib.sha256(data).hexdigest(), "MSIX digest mismatch.")
        manifest = _check_msix(data, expected, report)
        if "package" in entries:
            folder = source / "package"
            _check_path(folder, directory=True)
            require([p.name for p in folder.iterdir()] == ["AppxManifest.xml"]
                    and _read(folder / "AppxManifest.xml", MIB) == manifest,
                    "Exported manifest differs from the MSIX.")
        _check_path(destination.parent, directory=True)
        with zipfile.ZipFile(destination, "x", compression=zipfile.ZIP_STORED) as upload:
            upload.writestr(filename, data)
    except (OSError, ValueError, KeyError, RecursionError, ET.ParseError, zipfile.BadZipFile,
            NotImplementedError, EOFError, zlib.error) as error:
        raise Rejected("Cannot validate the Store input or create a new upload ZIP.") from error
    return filename, expected
