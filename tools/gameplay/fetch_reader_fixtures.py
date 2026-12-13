#!/usr/bin/env python3
"""Bardwidth 0.18.0 | Fetch pinned Reader inputs by Haytam Elbouhmidi."""

import argparse
import concurrent.futures
import hashlib
import json
from pathlib import Path
import sys

from fetch import ROOT, fetch_sample


VERSION = "0.18.0"
REQUIRED = (
    ("queue-corpus.json", "dota2-queue-2023", 323_455),
    ("league-legacy-corpus-0.16.0.json", "league-legacy-draft4", 831_723),
    ("shooter-queue-corpus-0.18.0.json", "valorant-interface-3", 175_544),
)


def fetch_fixture(directory, sample, expected_bytes):
    result = fetch_sample(directory, sample)
    if (directory / sample["file"]).stat().st_size != expected_bytes:
        raise ValueError(f"Original Reader fixture size changed: {sample['file']}")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, required=True)
    args = parser.parse_args()
    directory = args.directory.resolve()
    inputs = []
    for manifest_name, sample_id, expected_bytes in REQUIRED:
        manifest = ROOT / "tests/gameplay" / manifest_name
        data = json.loads(manifest.read_text(encoding="utf-8"))
        matches = [sample for sample in data["samples"] if sample["id"] == sample_id]
        if len(matches) != 1:
            raise ValueError(f"Expected one pinned fixture: {sample_id}")
        sample = matches[0]
        if "extraction" in sample:
            raise ValueError("Reader fixtures must use their original image bytes")
        inputs.append((manifest_name, sample, expected_bytes))

    failed = False
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        jobs = {
            pool.submit(fetch_fixture, directory, sample, expected_bytes): sample
            for _, sample, expected_bytes in inputs
        }
        for job in concurrent.futures.as_completed(jobs):
            sample = jobs[job]
            try:
                print(job.result(), flush=True)
            except Exception as error:
                failed = True
                print(f"Failed {sample['file']}: {error}", file=sys.stderr, flush=True)
    if failed:
        return 1

    summary = {
        "version": VERSION,
        "directory": str(directory),
        "fixtures": [
            {
                "id": sample["id"],
                "manifest": manifest,
                "file": sample["file"],
                "bytes": (directory / sample["file"]).stat().st_size,
                "sha256": hashlib.sha256((directory / sample["file"]).read_bytes()).hexdigest(),
            }
            for manifest, sample, _ in inputs
        ],
    }
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
