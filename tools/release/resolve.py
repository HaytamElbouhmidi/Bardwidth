#!/usr/bin/env python3
"""Resolve a published Bardwidth release to a verified mainline commit. Python 3.11+."""

import base64
import json
import os
import re
import sys
import tomllib
from urllib.request import HTTPRedirectHandler, Request, build_opener


REPOSITORY = "HaytamElbouhmidi/Bardwidth"
API = f"https://api.github.com/repos/{REPOSITORY}/"
PART = r"(0|[1-9][0-9]*)"
TAG = re.compile(rf"v{PART}\.{PART}\.{PART}")
SHA = re.compile(r"[0-9a-f]{40}")
MAX_RESPONSE = 16 * 1024 * 1024


class Rejected(Exception):
    """Only fixed, non-sensitive messages may be reported to Actions."""


def require(condition, message):
    if not condition:
        raise Rejected(message)


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def github(token):
    opener = build_opener(NoRedirect())

    def get(path):
        # Paths are constructed below from constants, numeric pages and validated IDs.
        request = Request(API + path, headers={
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": "2026-03-10",
            "User-Agent": "Bardwidth-release-check",
        })
        request.add_unredirected_header("Authorization", "Bearer " + token)
        with opener.open(request, timeout=30) as response:
            require(response.status == 200, "GitHub did not return the requested metadata.")
            data = response.read(MAX_RESPONSE + 1)
            require(len(data) <= MAX_RESPONSE, "GitHub metadata exceeded the size limit.")
            return json.loads(data)

    return get


def version(tag):
    match = TAG.fullmatch(tag) if isinstance(tag, str) else None
    require(match is not None, "Expected a stable vX.Y.Z tag without leading zeros.")
    return tuple(map(int, match.groups()))


def sha(value):
    require(isinstance(value, str) and SHA.fullmatch(value), "Invalid Git object ID.")
    return value


def stable(item):
    require(type(item.get("draft")) is bool and type(item.get("prerelease")) is bool,
            "Missing or invalid release visibility.")
    if item["draft"] or item["prerelease"]:
        return None
    require(type(item.get("id")) is int and item["id"] > 0 and
            isinstance(item.get("published_at"), str) and item["published_at"],
            "Expected a published release.")
    tag = item.get("tag_name")
    version(tag)
    return tag, item["id"]


def check_latest(get, latest):
    # GitHub allows a maintainer to designate an older release as "latest".
    # Check all published releases using numeric ordering, including older pages.
    target = version(latest[0])
    matches = 0
    for page in range(1, 51):
        rows = get(f"releases?per_page=100&page={page}")
        require(isinstance(rows, list) and len(rows) <= 100, "Invalid release list.")
        for row in rows:
            entry = stable(row)
            if entry is None:
                continue
            require(version(entry[0]) <= target, "A newer stable release exists.")
            if entry[0] == latest[0]:
                require(entry == latest, "Conflicting release IDs for the selected tag.")
                matches += 1
        if len(rows) < 100:
            require(matches == 1, "Latest release missing or duplicated in the release list.")
            return
    raise Rejected("Release history exceeds the verification limit.")


def reference(get, name):
    ref = get("git/ref/" + name)
    require(ref.get("ref") == "refs/" + name, "Unexpected Git reference.")
    obj = ref["object"]
    return obj["type"], sha(obj["sha"])


def peel(get, ref):
    kind, oid = ref
    seen = set()
    while kind == "tag":
        require(oid not in seen and len(seen) < 8, "Invalid annotated tag chain.")
        seen.add(oid)
        tag = get("git/tags/" + oid)
        require(tag.get("sha") == oid, "Unexpected annotated tag object.")
        obj = tag["object"]
        kind, oid = obj["type"], sha(obj["sha"])
    require(kind == "commit", "Release tag must point to a commit.")
    return oid


def resolve(get, requested="", expected=""):
    if requested:
        version(requested)
    if expected:
        sha(expected)
    latest = stable(get("releases/latest"))
    require(latest is not None, "GitHub latest must be a stable, published release.")
    tag = latest[0]
    require(not requested or requested == tag, "Only the latest stable release is eligible.")
    check_latest(get, latest)

    ref = reference(get, "tags/" + tag)
    commit = peel(get, ref)
    require(not expected or expected == commit, "Release tag differs from the desktop commit.")
    kind, main = reference(get, "heads/main")
    require(kind == "commit", "Expected a main branch commit.")
    if commit != main:
        comparison = get(f"compare/{commit}...{main}?per_page=1")
        require(comparison.get("status") == "ahead" and comparison.get("behind_by") == 0
                and comparison["merge_base_commit"]["sha"] == commit,
                "Release commit is outside main history.")

    manifest = get("contents/Cargo.toml?ref=" + commit)
    require(manifest.get("type") == "file" and manifest.get("path") == "Cargo.toml"
            and manifest.get("encoding") == "base64", "Missing Cargo.toml at release commit.")
    raw = base64.b64decode(manifest["content"].replace("\n", ""), validate=True)
    package = tomllib.loads(raw.decode("utf-8"))["package"]
    require(package.get("name") == "bardwidth" and package.get("version") == tag[1:],
            "Cargo package name or version differs from the release tag.")

    # Refuse to produce outputs if the tag or release changed while resolving.
    require(reference(get, "tags/" + tag) == ref and stable(get("releases/latest")) == latest,
            "Release changed during verification. Retry with the latest release.")
    return tag, commit


def main():
    try:
        require(os.getenv("GITHUB_REPOSITORY") == REPOSITORY, "Expected the official Bardwidth repository.")
        token = os.getenv("GH_TOKEN")
        output = os.getenv("GITHUB_OUTPUT")
        require(token and output, "Both GH_TOKEN and GITHUB_OUTPUT are required.")
        tag, commit = resolve(github(token), os.getenv("RELEASE_TAG", ""), os.getenv("RELEASE_SHA", ""))
        with open(output, "a", encoding="utf-8", newline="\n") as stream:
            stream.write(f"release_tag={tag}\nrelease_sha={commit}\n")
        return 0
    except Rejected as error:
        print(f"Release rejected. {error}", file=sys.stderr)
    except Exception:
        # Transport errors, response bodies and environment values can contain secrets.
        print("Release verification failed. Check GitHub access, metadata and output path.", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
