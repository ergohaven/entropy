#!/usr/bin/env python3
"""Install the existing Entropy launcher, AppStream metadata and icons for Flatpak."""

import argparse
import shutil
import xml.etree.ElementTree as ET
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
LINUX = ROOT / "packaging" / "linux"
APP_ID = "io.github.ergohaven.entropy"
NATIVE_LAUNCHER = "entropy-eh"


def install_desktop_assets(prefix):
    launcher = (LINUX / f"{NATIVE_LAUNCHER}.desktop").read_text(encoding="utf-8")
    overrides = {"Icon", "StartupWMClass"}
    replaced = set()
    lines = []
    for line in launcher.splitlines():
        key, sep, value = line.partition("=")
        if sep and key in overrides:
            if key in replaced or value != NATIVE_LAUNCHER:
                raise ValueError(f"Unexpected native desktop key: {line}")
            value = APP_ID
            replaced.add(key)
        lines.append(key + sep + value)
    if replaced != overrides:
        raise ValueError("Native desktop file lacks expected integration keys")

    metadata = ET.parse(LINUX / "com.ergohaven.entropy.metainfo.xml")
    component_id = metadata.find("id")
    launchable = metadata.find("launchable[@type='desktop-id']")
    if component_id is None or launchable is None or launchable.text != f"{NATIVE_LAUNCHER}.desktop":
        raise ValueError("Native AppStream metadata lacks the expected launcher identity")
    component_id.text = APP_ID
    launchable.text = f"{APP_ID}.desktop"

    desktop_path = prefix / "share" / "applications" / f"{APP_ID}.desktop"
    metainfo_path = prefix / "share" / "metainfo" / f"{APP_ID}.metainfo.xml"
    desktop_path.parent.mkdir(parents=True, exist_ok=True)
    metainfo_path.parent.mkdir(parents=True, exist_ok=True)
    desktop_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    metadata.write(metainfo_path, encoding="UTF-8", xml_declaration=True)

    icons_dir = ROOT / "assets" / "icons" / "hicolor"
    for source in sorted(icons_dir.glob("*/apps/entropy.png")):
        icon = prefix / "share" / "icons" / "hicolor" / source.relative_to(icons_dir)
        icon = icon.with_name(f"{APP_ID}.png")
        icon.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, icon)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prefix", type=Path, default=Path("/app"))
    install_desktop_assets(parser.parse_args().prefix)


if __name__ == "__main__":
    main()
