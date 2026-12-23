#!/usr/bin/env python3
"""Collect the exact public release inventory and its SHA-256 checksums."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import stat
import zipfile


SUFFIXES = (
    "x86_64.AppImage", "amd64.deb", "x86_64.rpm", "x86_64.pkg.tar.zst",
    "aarch64.AppImage", "arm64.deb", "aarch64.rpm", "aarch64.pkg.tar.zst",
    "windows-x86_64.exe", "macos-arm64.dmg", "macos-x86_64.dmg",
)
ARM64_SUFFIXES = SUFFIXES[4:8]
ARM64_ARCHIVE = 'linux-arm64.zip'
LOCAL_INPUT_SUFFIXES = SUFFIXES[:-2] + ('macos-universal.dmg',)
LOCAL_SUFFIXES = SUFFIXES[:4] + (ARM64_ARCHIVE,) + LOCAL_INPUT_SUFFIXES[8:]
MAX_MEMBER_SIZE = 512 * 1024**2


def file_hash(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def arm64_payload_names(tag):
    return {f'entropy-{tag}-{suffix}' for suffix in ARM64_SUFFIXES}


def arm64_mode(name):
    return stat.S_IFREG | (0o755 if name.endswith('.AppImage') else 0o644)


def arm64_archive_hashes(path, tag):
    """Verify the flat, exact inventory and hash each member without extraction."""
    try:
        with zipfile.ZipFile(path) as archive:
            entries = archive.infolist()
            expected = arm64_payload_names(tag)
            if len(entries) != len(expected) or {i.orig_filename for i in entries} != expected:
                raise ValueError('ARM64 ZIP inventory mismatch')
            hashes = {}
            for entry in entries:
                if (entry.create_system != 3 or entry.external_attr >> 16 != arm64_mode(entry.filename)
                        or entry.compress_type != zipfile.ZIP_STORED
                        or not 0 < entry.file_size <= MAX_MEMBER_SIZE or entry.file_size != entry.compress_size):
                    raise ValueError('invalid ARM64 ZIP member metadata')
                with archive.open(entry) as stream:
                    hashes[entry.filename] = hashlib.file_digest(stream, 'sha256').hexdigest()
            return hashes
    except (zipfile.BadZipFile, RuntimeError, NotImplementedError) as error:
        raise ValueError('invalid ARM64 ZIP payload') from error


def write_arm64_archive(inputs, output, tag):
    if set(inputs) != arm64_payload_names(tag):
        raise ValueError('ARM64 ZIP input inventory mismatch')
    expected = {}
    for name, path in inputs.items():
        info = path.lstat()
        if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= MAX_MEMBER_SIZE:
            raise ValueError(f'invalid ARM64 ZIP input: {name}')
        expected[name] = file_hash(path)
    # These are already compressed installation packages. Store their bytes
    # as-is, with fixed order, timestamps and permissions for repeatable output.
    with zipfile.ZipFile(output, 'x', compression=zipfile.ZIP_STORED) as archive:
        for name in sorted(inputs):
            member = zipfile.ZipInfo(name)
            member.create_system = 3  # Unix file modes, including AppImage's execute bit.
            member.external_attr = arm64_mode(name) << 16
            with inputs[name].open('rb') as src, archive.open(member, 'w') as dst:
                shutil.copyfileobj(src, dst, 1024**2)
    if arm64_archive_hashes(output, tag) != expected:
        raise ValueError('ARM64 ZIP payload checksum mismatch')
    return expected


def collect(source: Path, destination: Path, tag: str, *, local: bool = False) -> list[str]:
    if not re.fullmatch(r"v0\.(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*))?(?:-[0-9A-Za-z.-]+)?", tag):
        raise ValueError("unsupported release tag")
    expected = {f"entropy-{tag}-{suffix}" for suffix in (LOCAL_INPUT_SUFFIXES if local else SUFFIXES)}
    inputs = {}
    for path in source.rglob("*"):
        if path.is_symlink():
            raise ValueError(f"symlink in release inputs: {path}")
        if path.is_dir():
            continue
        if not path.is_file() or path.name in inputs or path.stat().st_size == 0:
            raise ValueError(f"invalid, empty or duplicate release input: {path}")
        inputs[path.name] = path
    if set(inputs) != expected:
        raise ValueError(f"release inventory mismatch: missing={sorted(expected - set(inputs))}, unexpected={sorted(set(inputs) - expected)}")
    if destination.exists():
        raise ValueError("release output directory already exists")
    destination.mkdir(parents=True)
    bundled = arm64_payload_names(tag) if local else set()
    digests = {}
    for name in sorted(expected - bundled):
        digest = file_hash(inputs[name])
        shutil.copyfile(inputs[name], destination / name)
        if file_hash(destination / name) != digest:
            raise ValueError(f"release copy checksum mismatch: {name}")
        digests[name] = digest
    if local:
        name = f'entropy-{tag}-{ARM64_ARCHIVE}'
        write_arm64_archive({n: inputs[n] for n in bundled}, destination / name, tag)
        digests[name] = file_hash(destination / name)
    checksums = [f'{digest}  {name}\n' for name, digest in sorted(digests.items())]
    (destination / "SHA256SUMS.txt").write_text("".join(checksums), encoding="utf-8")
    return sorted(set(digests) | {"SHA256SUMS.txt"})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--destination", required=True, type=Path)
    parser.add_argument("--tag", required=True)
    arguments = parser.parse_args()
    for name in collect(arguments.source, arguments.destination, arguments.tag):
        print(name)
