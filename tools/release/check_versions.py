"""Refuse cross-platform version drift before packaging or publishing."""

import json
from pathlib import Path
import runpy
import sys
import tomllib

from resolve import Rejected, require, version
from store_package import FIRST_ALIGNED_VERSION, package_version


def check(root, expected=None):
    def read(path):
        return (root / path).read_text(encoding="utf-8")

    manifest = tomllib.loads(read("Cargo.toml"))["package"]
    core = manifest["version"]
    tag = f"v{core}"
    require(manifest["name"] == "bardwidth" and version(tag) >= FIRST_ALIGNED_VERSION,
            "Expected the Bardwidth package with an aligned release version.")
    require(expected is None or tag == expected, "GitHub release tag differs from Cargo.")
    locked = tomllib.loads(read("Cargo.lock"))["package"]
    require([p["version"] for p in locked if p["name"] == "bardwidth"] == [core],
            "Cargo.lock differs from the app version.")
    public = package_version(tag)
    require(public == f"{core}.0", "Store package differs from the app version.")
    assets = json.loads(read("windows/store-assets.json"))
    require(assets["version"] == core, "Store assets have a different version.")
    installer = runpy.run_path(str(root / "linux/install-portable.py"))
    require(installer["VERSION"] == core, "Linux installer has a different version.")
    require(installer["public_version"](core) == public, "Linux and Store display versions differ.")
    pins = {"vision/" + a["file"]: (a["bytes"], a["sha256"])
            for a in assets["assets"] if a["kind"] == "model"}
    require(pins and pins == installer["model_pins"](core),
            "Linux and Windows recognition models differ for this version.")
    notes = root / "docs" / f"release-{tag}.md"
    if notes.exists():
        require(notes.read_text(encoding="utf-8").splitlines()[0] == f"# Bardwidth {public}",
                "Release notes must start with the public four-part version.")
    return public


if __name__ == "__main__":
    try:
        print(check(Path(__file__).resolve().parents[2], *sys.argv[1:]))
    except Rejected as exc:
        sys.exit(str(exc))
