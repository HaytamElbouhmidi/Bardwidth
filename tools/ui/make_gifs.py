#!/usr/bin/env python3
"""Bardwidth v0.24.0 | Encode native UI frame recordings as compact GitHub GIFs."""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from PIL import Image


def make_gifs(source: Path, destination: Path) -> None:
    manifest = json.loads((source / "recordings.json").read_text())
    destination.mkdir(parents=True, exist_ok=True)
    outputs = []
    for recording in manifest["recordings"]:
        captured = sorted(recording["frames"], key=lambda item: item["seconds"])
        if len(captured) < 2:
            raise ValueError("A motion recording needs at least two native frames")
        frames = []
        durations = []
        palette = None
        for index, sample in enumerate(captured):
            path = source / sample["file"]
            if not path.resolve().is_relative_to(source.resolve()):
                raise ValueError("Frame paths must stay inside the capture directory")
            with Image.open(path) as image:
                rgb = image.convert("RGB")
                if list(rgb.size) != manifest["viewport_pixels"]:
                    raise ValueError(f"Unexpected native frame dimensions in {path.name}")
                if palette is None:
                    palette = rgb.quantize(colors=192, method=Image.Quantize.MEDIANCUT)
                frames.append(rgb.quantize(palette=palette, dither=Image.Dither.NONE))
            if index + 1 < len(captured):
                seconds = captured[index + 1]["seconds"] - sample["seconds"]
                durations.append(max(10, round(seconds * 100) * 10))
            else:
                durations.append(800)
        target = destination / f"{recording['name']}.gif"
        frames[0].save(
            target,
            save_all=True,
            append_images=frames[1:],
            duration=durations,
            loop=0,
            optimize=True,
            disposal=1,
        )
        with Image.open(target) as generated:
            if generated.n_frames < 2:
                raise ValueError(f"The native recording {target.name} has no visible motion")
            frame_count = generated.n_frames
        outputs.append(
            {
                "file": target.name,
                "description": recording["description"],
                "native_frames": len(captured),
                "gif_frames": frame_count,
                "bytes": target.stat().st_size,
                "sha256": hashlib.sha256(target.read_bytes()).hexdigest(),
            }
        )
        print(f"Encoded {target.name} from {len(captured)} native frames")
    result = {
        "version": manifest["version"],
        "author": manifest["author"],
        "sample_data": True,
        "renderer": manifest["renderer"],
        "capture": manifest["capture"],
        "viewport_pixels": manifest["viewport_pixels"],
        "encoding": "192 color global GIF palette, observed frame timing and an 800 ms end hold",
        "recordings": outputs,
        "limits": manifest["limits"],
    }
    (destination / "motion-manifest.json").write_text(json.dumps(result, indent=2) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Directory containing recordings.json")
    parser.add_argument("destination", type=Path, help="Directory for GIFs and their manifest")
    args = parser.parse_args()
    make_gifs(args.source, args.destination)


if __name__ == "__main__":
    main()
