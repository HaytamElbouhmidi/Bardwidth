"""Bind v2 package signing to one stable, attested Bardwidth Linux release."""
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools" / "release"))
import resolve

REPO = resolve.REPOSITORY
FILE = "Bardwidth-Linux-x64.tar.gz"
FIRST_COMMIT = "c2807c7f5357f73813e968dee9e5336230019947"
FIRST_DIGEST = "f54d10661f0f111755df8f2392dfda729f798d68c274d62db40d5fded8c97da8"
REPAIR = (
    "Use the exact attested Linux archive from Desktop builds on main for this tag. "
    "Once the archive and its attestation are available, rerun Sign and publish Linux v2 on main."
)


def snapshot(get, tag, commit):
    resolve.version(tag)
    resolve.sha(commit)
    release = get("releases/latest")
    current = resolve.stable(release)
    if not current or current[0] != tag:
        raise resolve.Rejected("The latest stable release changed. Review the release and retry.")
    if resolve.peel(get, resolve.reference(get, "tags/" + tag)) != commit:
        raise resolve.Rejected("The release tag moved. Review the release and retry.")
    assets = [a for a in release["assets"] if a["name"] == FILE]
    if len(assets) != 1 or assets[0]["state"] != "uploaded":
        raise resolve.Rejected(f"The release needs exactly one complete {FILE}. {REPAIR}")
    asset = assets[0]
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", asset.get("digest") or ""):
        raise resolve.Rejected(f"The Linux archive has no SHA-256 digest. {REPAIR}")
    for value in (release["id"], asset["id"], asset["size"]):
        if type(value) is not int or value <= 0:
            raise resolve.Rejected("Invalid release or asset metadata.")
    if asset["size"] > 256 * 1024 * 1024:
        raise resolve.Rejected("The Linux archive exceeds the portable installer size limit.")
    digest = asset["digest"][7:]
    if tag == "v1.0.0" and (commit != FIRST_COMMIT or digest != FIRST_DIGEST):
        raise resolve.Rejected("The pinned v1.0.0 source or original release asset has changed.")
    return dict(version=tag[1:], commit=commit, digest=digest, size=asset["size"],
                release_id=release["id"], asset_id=asset["id"])


def verify_archive(record):
    path = Path(FILE)
    with path.open("rb") as stream:
        if path.stat().st_size != record["size"] or hashlib.file_digest(stream, "sha256").hexdigest() != record["digest"]:
            raise resolve.Rejected("The downloaded Linux archive differs from GitHub's release metadata.")
    if record["version"] != "1.0.0":
        for delay in (0, 5, 15):
            time.sleep(delay)
            result = subprocess.run([
                "gh", "attestation", "verify", FILE, "--repo", REPO,
                "--signer-workflow", f"{REPO}/.github/workflows/windows.yml",
                "--source-ref", "refs/heads/main", "--source-digest", record["commit"],
                "--deny-self-hosted-runners",
            ])
            if result.returncode == 0:
                break
        else:
            raise resolve.Rejected(f"Trusted build provenance could not be verified. {REPAIR}")
    # Reject bad versions, markers, binaries, model pins and paths before accessing the signing key.
    installer = runpy.run_path(str(Path(__file__).with_name("install-portable.py")))
    with tempfile.TemporaryDirectory() as temp:
        installer["extract_release"](path, Path(temp) / "app", record["version"])


def main():
    resolve.require(os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_REF"] == "refs/heads/main",
                    "Run this workflow on the official main branch.")
    get = resolve.github(os.environ["GH_TOKEN"])
    tag, sha = os.environ["RELEASE_TAG"], os.environ["RELEASE_SHA"]
    if sys.argv[1:] == ["--recheck"]:
        snapshot_before_signing = json.loads(os.environ["RELEASE_SNAPSHOT"])
        # A competing higher version may have been published without the "latest" badge.
        resolve.check_latest(get, (tag, snapshot_before_signing["release_id"]))
        if snapshot(get, tag, sha) != snapshot_before_signing:
            raise resolve.Rejected("The release or Linux archive changed during signing. Review it and rerun on main.")
        return
    if os.environ.get("MANUAL_REPAIR") != "true":
        resolve.require(tag and sha, "The calling workflow must supply the release tag and commit.")
    tag, sha = resolve.resolve(get, tag, sha)
    record = snapshot(get, tag, sha)
    subprocess.run(["gh", "release", "download", tag, "--repo", REPO, "--pattern", FILE], check=True)
    verify_archive(record)
    if snapshot(get, tag, sha) != record:
        raise resolve.Rejected("The release changed during verification. Review it and rerun on main.")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"snapshot={json.dumps(record, separators=(',', ':'))}", file=output)


if __name__ == "__main__":
    try:
        main()
    except resolve.Rejected as error:
        sys.exit(f"Linux release verification failed. {error}")
    except Exception:
        sys.exit(f"Check GitHub access and the portable archive contents. {REPAIR}")
