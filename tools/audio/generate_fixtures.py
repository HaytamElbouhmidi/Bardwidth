#!/usr/bin/env python3
"""Bardwidth v0.14.0 | Rebuild my small AAC regression fixtures from generated tones.

Haytam Elbouhmidi, Mechanical Engineer
"""

import hashlib
import json
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests" / "audio"


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    commands = {}
    for name, fragmented, silent in [
        ("aac-lc-flat.m4a", False, False),
        ("aac-lc-fragmented.m4a", True, False),
        ("aac-lc-silence.m4a", False, True),
    ]:
        command = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y"]
        if silent:
            command += ["-f", "lavfi", "-i", "anullsrc=r=44100:cl=mono", "-t", "0.25"]
        else:
            command += [
                "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=1",
                "-f", "lavfi", "-i", "sine=frequency=880:sample_rate=44100:duration=1",
                "-filter_complex", "[0:a][1:a]concat=n=2:v=0:a=1[a]", "-map", "[a]",
            ]
        command += [
            "-c:a", "aac", "-profile:a", "aac_low", "-b:a", "96k",
            "-ac", "2" if fragmented else "1", "-map_metadata", "-1",
            "-fflags", "+bitexact", "-flags:a", "+bitexact",
        ]
        if fragmented:
            command += ["-movflags", "empty_moov+default_base_moof+frag_keyframe", "-frag_duration", "250000"]
        else:
            command += ["-movflags", "+faststart"]
        subprocess.run(command + [str(OUTPUT / name)], check=True)
        commands[name] = command + [name]
    manifest = {
        "version": "0.14.0",
        "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "source": "Self-generated 440 Hz and 880 Hz tones and digital silence",
        "ffmpeg": subprocess.check_output(["ffmpeg", "-version"], text=True).splitlines()[0],
        "fixtures": [
            {"name": name, "sha256": hashlib.sha256((OUTPUT / name).read_bytes()).hexdigest(),
             "bytes": (OUTPUT / name).stat().st_size, "command": command}
            for name, command in commands.items()
        ],
    }
    (OUTPUT / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps({row["name"]: row["bytes"] for row in manifest["fixtures"]}))


if __name__ == "__main__":
    main()
