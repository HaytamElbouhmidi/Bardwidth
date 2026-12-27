"""Generate and verify Bardwidth's native icons from a single six-rectangle SVG.

No fonts, browser, network or third-party imaging package is needed. The rasterizer
covers rounded rectangles only. Reject any new geometry until it is supported.
"""
import argparse
from math import sqrt
from pathlib import Path
from struct import pack, unpack_from
import xml.etree.ElementTree as ET
import zlib

ROOT = Path(__file__).resolve().parents[1] / "assets" / "branding"
ICO = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
SIZES = sorted(set(ICO) | {30, 36, 44, 50, 60, 72, 80, 88, 100, 150, 176, 200, 300, 512, 600, 1024})
NS = "{http://www.w3.org/2000/svg}"


def shape_data():
    root = ET.parse(ROOT / "bardwidth.svg").getroot()
    if root.tag != NS + "svg" or root.get("viewBox") != "0 0 64 64" or len(root) != 6:
        raise ValueError("Expected one background and five bars in a 64-unit viewBox")
    rectangles = []
    for i, rect in enumerate(root):
        if (rect.tag != NS + "rect" or set(rect.attrib) != {"x", "y", "width", "height", "rx", "fill"}
                or rect.get("fill") != ("#FFFFFF" if i else "#00843D")):
            raise ValueError("Unexpected shape, style or colour in Bardwidth logo")
        rectangles.append(tuple(float(rect.get(k)) for k in ("x", "y", "width", "height", "rx")))
    return rectangles


def chunk(name, payload):
    return pack(">I", len(payload)) + name + payload + pack(">I", zlib.crc32(name + payload))


def raster(rectangles, size):
    # Accumulate subpixel scanline coverage at edges. All five bars are opaque
    # white, disjoint, and entirely inside the opaque part of the green tile.
    scale = size / 64
    shapes = [tuple(v * scale for v in rect) for rect in rectangles]
    samples = 16
    rows = bytearray()
    for row in range(size):
        tile = [0.] * size
        bars = [0.] * size
        for index, (x, y, width, height, r) in enumerate(shapes):
            if row + 1 <= y or row >= y + height:
                continue
            coverage = bars if index else tile
            for step in range(samples):
                py = row + (step + 0.5) / samples
                if not y <= py < y + height:
                    continue
                dy = max(0., y + r - py, py - (y + height - r))
                inset = r - sqrt(max(0., r * r - dy * dy))
                left, right = x + inset, x + width - inset
                first, last = int(left), min(int(right), size - 1)
                if first == last:
                    coverage[first] += right - left
                else:
                    coverage[first] += first + 1 - left
                    coverage[last] += right - last
                    for col in range(first + 1, last):
                        coverage[col] += 1
        rows.append(0)
        for alpha, white in zip(tile, bars):
            if white:
                ratio = white / samples
                rows.extend((round(255 * ratio), round(132 + 123 * ratio), round(61 + 194 * ratio), 255))
            else:
                rows.extend((0, 132, 61, round(255 * alpha / samples)))
    return bytes(rows)


def png(size, pixels):
    header = pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) +
            chunk(b"IDAT", zlib.compress(pixels, 9)) + chunk(b"IEND", b""))


def ico(images):
    offset = 6 + 16 * len(ICO)
    data = bytearray(pack("<HHH", 0, 1, len(ICO)))
    for size in ICO:
        side = size % 256
        data.extend(pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(images[size]), offset))
        offset += len(images[size])
    return bytes(data) + b"".join(images[n] for n in ICO)


def check_or_write(write=False, exe=None):
    shapes = shape_data()
    images = {}
    for size in SIZES:
        path = ROOT / f"bardwidth-{size}.png"
        pixels = raster(shapes, size)
        if write:
            path.write_bytes(png(size, pixels))
        data = path.read_bytes()
        # Compare pixels, allowing different zlib versions on Windows and Linux.
        length = unpack_from(">I", data, 33)[0]
        compressed = data[41:41 + length]
        expected = png(size, pixels)[:33] + chunk(b"IDAT", compressed) + chunk(b"IEND", b"")
        if expected != data or zlib.decompress(compressed) != pixels:
            raise ValueError(f"Regenerate {path.name} with python tools/branding.py --write")
        images[size] = data
    icon = ROOT / "bardwidth.ico"
    if write:
        icon.write_bytes(ico(images))
    if icon.read_bytes() != ico(images):
        raise ValueError("The Windows icon differs from the PNGs")
    if exe:
        binary = exe.read_bytes()
        for size in ICO:
            if images[size] not in binary:
                raise ValueError(f"Missing {size}px launcher icon in {exe.name}")
    print(f"Verified {len(images)} Bardwidth PNGs and {len(ICO)} Windows icon sizes.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate tracked assets")
    parser.add_argument("--exe", type=Path, help="also verify the compiled Windows executable")
    args = parser.parse_args()
    check_or_write(args.write, args.exe)
