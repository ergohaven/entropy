#!/usr/bin/env python3
"""Derive platform icons from the unchanged, user-provided PNG artwork.

Pillow is needed only when replacing the artwork, not when building Entropy.
"""
import os
from pathlib import Path
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SIZES = (16, 32, 48, 64, 128, 256)


def main():
    source = Path(os.environ.get("SRC", ROOT / "assets/entropy.png"))
    output = Path(os.environ.get("OUT", ROOT / "assets/icons/hicolor"))
    with Image.open(source) as original:
        if original.format != "PNG" or original.width != original.height or original.width < 1024:
            raise ValueError("Use a square PNG source of at least 1024 x 1024 pixels")
        image = original.convert("RGBA")

    # Prepare every conversion before replacing any existing platform asset.
    with tempfile.TemporaryDirectory(prefix="entropy-icons-") as temporary:
        staging = Path(temporary)
        files = []
        for size in SIZES:
            icon = staging / f"entropy-{size}.png"
            image.resize((size, size), Image.Resampling.LANCZOS).save(icon, format="PNG")
            files.append((icon, output / f"{size}x{size}/apps/entropy.png"))
        windows = staging / "entropy.ico"
        image.save(windows, format="ICO", sizes=[(size, size) for size in SIZES])
        files.append((windows, ROOT / "assets/entropy.ico"))
        macos = staging / "entropy.icns"
        image.save(macos, format="ICNS")
        files.append((macos, ROOT / "assets/entropy.icns"))
        for prepared, destination in files:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(prepared.read_bytes())
            print(f"Wrote {destination.relative_to(ROOT) if destination.is_relative_to(ROOT) else destination}")


if __name__ == "__main__":
    main()
