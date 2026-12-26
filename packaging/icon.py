"""Dessine l'icône d'Atelier RAW (un diaphragme) et fabrique AtelierRAW.icns."""

import math
import pathlib
import struct
import subprocess
import tempfile
import zlib

SIZE = 1024
AMBER = (218, 165, 96)
BLADES = 6
OUTER, INNER, GAP = 272, 118, 11


def inside_square(x, y):
    """Le carré arrondi des icônes macOS : 824 points, rayon 185."""
    half, radius = 412, 185
    dx, dy = max(abs(x) - (half - radius), 0), max(abs(y) - (half - radius), 0)
    return dx * dx + dy * dy <= radius * radius


def opening():
    return [
        (INNER * math.cos(2 * math.pi * i / BLADES + 0.26), INNER * math.sin(2 * math.pi * i / BLADES + 0.26))
        for i in range(BLADES)
    ]


CORNERS = opening()


def colour(x, y):
    if not inside_square(x, y):
        return (0, 0, 0, 0)
    shade = round(30 - 14 * (y + 412) / 824)
    dark = (shade, shade, shade, 255)
    if x * x + y * y > OUTER * OUTER:
        return dark
    edges = list(zip(CORNERS, CORNERS[1:] + CORNERS[:1]))
    if all((bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0 for (ax, ay), (bx, by) in edges):
        return dark
    # Chaque lame est séparée par le prolongement d'un côté de l'ouverture.
    for (ax, ay), (bx, by) in edges:
        ux, uy = bx - ax, by - ay
        length = math.hypot(ux, uy)
        ux, uy = ux / length, uy / length
        along = (x - bx) * ux + (y - by) * uy
        if along >= 0 and abs((x - bx) * uy - (y - by) * ux) <= GAP:
            return dark
    return (*AMBER, 255)


def pixel(i, j):
    samples = [colour(i + dx - SIZE / 2, j + dy - SIZE / 2) for dx in (0.25, 0.75) for dy in (0.25, 0.75)]
    alpha = sum(s[3] for s in samples)
    if not alpha:
        return bytes(4)
    rgb = [round(sum(s[c] * s[3] for s in samples) / alpha) for c in range(3)]
    return bytes([*rgb, round(alpha / 4)])


def png(path):
    rows = b"".join(b"\0" + b"".join(pixel(i, j) for i in range(SIZE)) for j in range(SIZE))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def main():
    here = pathlib.Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory() as work:
        full = pathlib.Path(work, "icon.png")
        png(full)
        iconset = pathlib.Path(work, "AtelierRAW.iconset")
        iconset.mkdir()
        for points in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                side = str(points * scale)
                out = iconset / f"icon_{points}x{points}{suffix}.png"
                subprocess.run(["sips", "-z", side, side, full, "--out", out], check=True, capture_output=True)
        subprocess.run(["iconutil", "-c", "icns", iconset, "-o", here / "AtelierRAW.icns"], check=True)


if __name__ == "__main__":
    main()
