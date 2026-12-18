#!/usr/bin/env python3
"""Draws TableMan's app icon, the same design as the web app's web/public/icon.svg, as PNG and ICO
files in server/assets. Uses only the Python standard library. Run it again after changing the design:

    python3 docs/scripts/make_icons.py
"""
import math
import os
import struct
import zlib

OUT = os.path.join(os.path.dirname(__file__), "..", "..", "server", "assets")

# The design in icon.svg's 48x48 view box, turned by -8 degrees around its centre.
ANGLE = math.radians(8)  # undoing the -8 degree turn
GREEN, WHITE, GOLD = (0x24, 0x5B, 0x45), (0xFF, 0xFF, 0xFF), (0xE6, 0xD5, 0x8C)
LINES = [((17, 17), (17, 31), WHITE), ((31, 19), (31, 29), WHITE), ((24, 13), (24, 35), GOLD)]


def in_square(x, y):
    """Inside the rounded square from (3, 3) to (45, 45) with corner radius 13."""
    left, top, right, bottom, r = 3, 3, 45, 45, 13
    if not (left <= x <= right and top <= y <= bottom):
        return False
    cx = min(max(x, left + r), right - r)
    cy = min(max(y, top + r), bottom - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def on_line(x, y, start, end):
    """Within the 4-wide line with round ends from start to end (both vertical here)."""
    (x1, y1), (_, y2) = start, end
    nearest = min(max(y, y1), y2)
    return (x - x1) ** 2 + (y - nearest) ** 2 <= 4


def colour_at(x, y):
    """The colour at a point of the view box, or None outside the icon."""
    dx, dy = x - 24, y - 24
    ux = 24 + dx * math.cos(ANGLE) - dy * math.sin(ANGLE)
    uy = 24 + dx * math.sin(ANGLE) + dy * math.cos(ANGLE)
    if not in_square(ux, uy):
        return None
    for start, end, colour in reversed(LINES):
        if on_line(ux, uy, start, end):
            return colour
    return GREEN


def draw(size):
    """RGBA pixels, smoothed by sampling each pixel several times."""
    samples = 4 if size <= 256 else 2
    rows = []
    for py in range(size):
        row = bytearray()
        for px in range(size):
            r = g = b = a = 0
            for sy in range(samples):
                for sx in range(samples):
                    x = (px + (sx + 0.5) / samples) * 48 / size
                    y = (py + (sy + 0.5) / samples) * 48 / size
                    colour = colour_at(x, y)
                    if colour:
                        r += colour[0]; g += colour[1]; b += colour[2]; a += 1
            n = samples * samples
            row += bytes((r // a, g // a, b // a, 255 * a // n)) if a else bytes(4)
        rows.append(bytes(row))
    return rows


def png(rows):
    size = len(rows)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    raw = b"".join(b"\x00" + row for row in rows)
    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def ico(images):
    """An ICO file holding PNG images, as Windows Vista and newer read them."""
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, data = b"", b""
    for size, image in images:
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset + len(data))
        data += image
    return header + entries + data


def main():
    os.makedirs(OUT, exist_ok=True)
    pngs = {size: png(draw(size)) for size in (16, 24, 32, 48, 64, 256, 1024)}
    with open(os.path.join(OUT, "icon.png"), "wb") as f:  # the window icon
        f.write(pngs[256])
    with open(os.path.join(OUT, "icon-1024.png"), "wb") as f:  # source for the Mac app icon
        f.write(pngs[1024])
    with open(os.path.join(OUT, "icon.ico"), "wb") as f:  # the Windows program icon
        f.write(ico([(size, pngs[size]) for size in (16, 24, 32, 48, 64, 256)]))
    print("Icons written to", os.path.normpath(OUT))


if __name__ == "__main__":
    main()
