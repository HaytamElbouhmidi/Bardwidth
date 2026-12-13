#!/usr/bin/env python3
"""Bardwidth v0.14.0 | Check audio selection with yt-dlp's own parser, without network.

Haytam Elbouhmidi, Mechanical Engineer
"""

import hashlib
import json
from pathlib import Path
import re
import sys

import yt_dlp
from yt_dlp.utils import match_filter_func
from yt_dlp.version import __version__


ROOT = Path(__file__).resolve().parents[2]


def main():
    source = (ROOT / "src" / "youtube.rs").read_text()
    selector = re.search(r'const AUDIO_FORMAT: &str = "([^"]+)"', source).group(1)
    audio_filter = re.search(r'const AUDIO_FILTER: &str = "([^"]+)"', source).group(1)
    helper = yt_dlp.YoutubeDL({"quiet": True})
    select = helper.build_format_selector(selector)

    def audio(identifier, codec="mp4a.40.2", protocol="https", channels=2):
        return {"format_id": identifier, "ext": "m4a", "acodec": codec, "vcodec": "none",
                "protocol": protocol, "audio_channels": channels,
                "url": "https://example.invalid/generated-test-audio"}

    cases = [
        ("ordinary_aac_lc", [audio("139", "mp4a.40.5"), audio("140")], ["140"]),
        ("he_aac_only", [audio("139", "mp4a.40.5")], []),
        ("aac_lc_fallback", [audio("140-drc")], ["140-drc"]),
        ("wrong_profile_on_140", [audio("140", "mp4a.40.5")], []),
        ("hls_only", [audio("140", protocol="m3u8_native")], []),
        ("unsupported_surround", [audio("140", channels=6)], []),
        ("unknown_channel_count", [audio("140", channels=None)], ["140"]),
    ]
    results = []
    for name, formats, expected in cases:
        context = {"formats": formats, "has_merged_format": False, "incomplete_formats": False}
        actual = [item["format_id"] for item in select(context)]
        results.append({"case": name, "expected": expected, "actual": actual, "passed": actual == expected})
    check_filter = match_filter_func([audio_filter])
    for size, expected in [(None, True), (2_000_000, True), (60_000_000, False)]:
        info = {"id": "generated", "title": "Generated case", "live_status": "not_live"}
        if size is not None:
            info["filesize"] = size
        actual = check_filter(info) is None
        results.append({"case": "filesize_" + str(size), "expected": expected,
                        "actual": actual, "passed": actual == expected})
    report = {"version": "0.14.0", "yt_dlp_version": __version__, "network_used": False,
              "source_sha256": hashlib.sha256(source.encode()).hexdigest(),
              "selector": selector, "match_filter": audio_filter, "results": results}
    print(json.dumps(report, indent=2))
    return 0 if all(row["passed"] for row in results) else 1


if __name__ == "__main__":
    sys.exit(main())
