#!/usr/bin/env python3
"""Bardwidth 0.14.0 | Compare published Windows payloads without ZIP timestamp assumptions."""

import argparse
import hashlib
from pathlib import Path
import zipfile


def sha256(stream):
    digest = hashlib.sha256()
    for block in iter(lambda: stream.read(64 * 1024), b""):
        digest.update(block)
    return digest.digest()


def verify(archive, root, expected):
    with zipfile.ZipFile(archive) as package:
        files = [item for item in package.infolist() if not item.is_dir()]
        if len(files) != len(expected) or {item.filename for item in files} != expected:
            raise ValueError(f"Unexpected file set in {archive.name}")
        for entry in files:
            source = root / entry.filename
            if source.is_symlink() or not source.is_file() or source.stat().st_size != entry.file_size:
                raise ValueError(f"File type or size differs for {entry.filename}")
            with source.open("rb") as original, package.open(entry) as published:
                if sha256(original) != sha256(published):
                    raise ValueError(f"Published bytes differ for {entry.filename}")
    print(f"Verified the exact published payload in {archive.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", required=True, type=Path)
    parser.add_argument("--legacy", required=True, type=Path)
    parser.add_argument("--full", required=True, type=Path)
    args = parser.parse_args()
    root = args.directory
    common = {
        "Bardwidth.exe", "README.md", "LICENSE", "THIRD-PARTY-NOTICES.md",
        "vision/text-detection.onnx", "vision/text-recognition.onnx",
    }
    common.update(path.relative_to(root).as_posix() for path in (root / "docs").glob("*.png"))
    full = common | {
        "licenses/Node-LICENSE.txt", "licenses/yt-dlp-LICENSE.txt",
        "licenses/yt-dlp-THIRD-PARTY-LICENSES.txt",
    }
    full.update(path.relative_to(root).as_posix() for path in (root / "runtime").iterdir())
    verify(args.legacy, root, common)
    verify(args.full, root, full)


if __name__ == "__main__":
    main()
