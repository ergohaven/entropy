#!/usr/bin/env python3
"""Experimental Linux packager: two same-source macOS app ZIPs to one signed DMG.

The caller must bind both input ZIPs to the same Entropy commit. This does not
publish, notarize or substitute for macOS installation/upgrade acceptance.
"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import plistlib
import re
import stat
import struct
import subprocess
import sys
import tempfile
import zipfile

from stage_macos_release_binary import (
    BINARY, PLIST, TARGETS, public_version, read_source, validate_archive, validate_bundle,
)

ROOT = Path(__file__).resolve().parents[1]
ARM64 = 0x0100000C
INTEL = 0x01000007
BUNDLE_ID = b'com.ergohaven.entropy'
ICON = 'Entropy.app/Contents/Resources/entropy.icns'
RESOURCES = 'Entropy.app/Contents/_CodeSignature/CodeResources'


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def slices(data):
    require(len(data) >= 48 and struct.unpack_from('>2I', data) == (0xCAFEBABE, 2),
            'expected a two-slice universal Mach-O')
    parts, ranges = {}, []
    for index in range(2):
        cpu, subtype, offset, size, align = struct.unpack_from('>5I', data, 8 + index * 20)
        require(cpu in (ARM64, INTEL) and cpu not in parts and align <= 30
                and offset >= 48 and not offset % (1 << align)
                and size >= 32 and offset + size <= len(data), 'invalid universal slice table')
        magic, actual_cpu, actual_subtype, filetype, count, commands, _, _ = struct.unpack_from('<8I', data, offset)
        require((magic, actual_cpu, actual_subtype, filetype) == (0xFEEDFACF, cpu, subtype, 2)
                and 32 + commands <= size and count <= commands // 8, 'invalid universal executable slice')
        parts[cpu] = data[offset:offset + size]
        ranges.append((offset, offset + size))
    ranges.sort()
    require(ranges[0][1] <= ranges[1][0], 'overlapping universal slices')
    return parts


def requirements(pin):
    require(re.fullmatch(r'[0-9a-fA-F]{40}', pin), 'invalid certificate fingerprint')
    cert = bytes.fromhex(pin)
    # Designated => anchor = H"fingerprint" and identifier "bundle.id".
    expr = (struct.pack('>5I', 1, 6, 4, 0xFFFFFFFF, len(cert)) + cert
            + struct.pack('>2I', 2, len(BUNDLE_ID)) + BUNDLE_ID + b'\0' * (-len(BUNDLE_ID) % 4))
    rule = struct.pack('>2I', 0xFADE0C00, 8 + len(expr)) + expr
    return struct.pack('>5I', 0xFADE0C01, 20 + len(rule), 1, 3, 20) + rule


def run(tool, *args, data=None):
    result = subprocess.run([str(tool), *map(str, args)], input=data,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, timeout=180)
    require(result.returncode == 0, f'{Path(tool).name} failed ({result.returncode})')
    return result.stdout


def read_certificate(p12, password):
    openssl = '/usr/bin/openssl'
    args = ('-in', p12, '-passin', f'file:{password}', '-clcerts', '-nokeys')
    result = subprocess.run([openssl, 'pkcs12', *map(str, args)], capture_output=True,
                            env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, timeout=30)
    if result.returncode and b'unsupported' in result.stderr.lower():
        leaf = run(openssl, 'pkcs12', '-legacy', *args)
    else:
        require(result.returncode == 0, f'openssl pkcs12 failed ({result.returncode})')
        leaf = result.stdout
    require(leaf.count(b'-----BEGIN CERTIFICATE-----') == 1, 'expected one leaf certificate')
    return run(openssl, 'x509', '-outform', 'DER', data=leaf)


def release_pin():
    text = (ROOT / 'scripts/macos_stable_signing.sh').read_text()
    matches = re.findall(r'(?m)^MACOS_RELEASE_CERTIFICATE_SHA1=([A-F0-9]{40})$', text)
    require(len(matches) == 1, 'release certificate pin is missing or ambiguous')
    return matches[0].lower()


def private_file(path):
    mode = path.lstat()
    require(stat.S_ISREG(mode.st_mode) and not mode.st_mode & 0o077,
            'signing inputs must be regular files readable only by the owner')


def read_bundle(path, target, version):
    expected = f'entropy-v{version}-macos-{TARGETS[target][0]}.app.zip'
    require(path.name == expected, 'expected a versioned thin app ZIP')
    data = read_source(path.parent, expected)
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        contents = validate_archive(archive)
        binary = validate_bundle(archive, contents, target, version)
        icon = archive.read(ICON)
    return binary, contents[PLIST], icon, hashlib.sha256(data).hexdigest()


def package(arm_zip, intel_zip, out, *, rcodesign, zapp, seven_zip, p12, password,
            version, pin):
    for path in (p12, password):
        private_file(path)
    require(not out.exists() and not out.is_symlink(), 'refusing to overwrite DMG')
    arm, ap, ai, a_digest = read_bundle(arm_zip, 'aarch64-apple-darwin', version)
    intel, ip, ii, i_digest = read_bundle(intel_zip, 'x86_64-apple-darwin', version)
    require(plistlib.loads(ap) == plistlib.loads(ip) and ai == ii, 'bundle metadata differs between architectures')
    openssl = '/usr/bin/openssl'
    cert = read_certificate(p12, password)
    require(hashlib.sha1(cert).hexdigest() == pin.lower(), 'signing certificate differs from pin')
    rule = requirements(pin)
    with tempfile.TemporaryDirectory(prefix='.entropy-universal-', dir=out.parent) as temp:
        work = Path(temp)
        (work / 'arm64').write_bytes(arm)
        (work / 'intel').write_bytes(intel)
        (work / 'requirement').write_bytes(rule[20:])
        app = work / 'Entropy.app'
        exe = work / BINARY
        exe.parent.mkdir(parents=True, mode=0o755)
        (work / ICON).parent.mkdir(mode=0o755)
        (work / PLIST).write_bytes(ap)
        (work / ICON).write_bytes(ai)
        run(rcodesign, 'macho-universal-create', '--config-file', '/dev/null',
            '--output', exe, work / 'arm64', work / 'intel')
        require(slices(exe.read_bytes()) == {ARM64: arm, INTEL: intel}, 'combined input bytes differ')
        exe.chmod(0o755)
        run(rcodesign, 'sign', '--config-file', '/dev/null', '--timestamp-url', 'none',
            '--code-signature-flags', 'runtime', '--code-requirements-file', work / 'requirement',
            '--p12-file', p12, '--p12-password-file', password, app)
        slices(exe.read_bytes())
        for index in range(2):
            args = ('extract', '--config-file', '/dev/null', '--universal-index', index)
            require(run(rcodesign, *args, 'requirements-raw', exe) == rule,
                    'signed designated requirement differs from pin')
            directory = run(rcodesign, *args, 'code-directory', exe)
            require(b'RUNTIME' in directory and BUNDLE_ID in directory, 'signed identifier or runtime flag differs')
            (work / 'directory').write_bytes(run(rcodesign, *args, 'code-directory-raw', exe))
            (work / 'cms').write_bytes(run(rcodesign, *args, 'cms-raw', exe))
            # Independently verify the CMS signature, then compare the verified
            # signer to the pinned leaf (not the system's public CA trust store).
            run(openssl, 'cms', '-verify', '-binary', '-inform', 'DER', '-in', work / 'cms',
                '-content', work / 'directory', '-noverify', '-signer', work / 'signer', '-out', '/dev/null')
            require(run(openssl, 'x509', '-in', work / 'signer', '-outform', 'DER') == cert,
                    'CMS signer differs from pinned certificate')
        image = work / 'universal.dmg'
        run(zapp, 'dmg', '--no-config', '--no-sign', '--no-notarize', '--app', app,
            '--icon', work / ICON, '--fs', 'apfs', '--format', 'udzo', '--title', 'Entropy', '--out', image)
        run(seven_zip, 't', '-bd', image)
        inventory = run(seven_zip, 'l', '-slt', image)
        require(any(b'Path = Applications\n' in entry and b'Symbolic Link = /Applications' in entry
                    for entry in inventory.replace(b'\r\n', b'\n').split(b'\n\n')),
                'DMG lacks the original /Applications symlink')
        names = (PLIST, ICON, BINARY, RESOURCES)
        for name in names:
            require(run(seven_zip, 'x', '-so', image, name) == (work / name).read_bytes(),
                    'DMG changed signed bundle contents')
        receipt = {'arm64_zip_sha256': a_digest, 'x86_64_zip_sha256': i_digest,
                   'dmg_sha256': hashlib.sha256(image.read_bytes()).hexdigest(), 'version': version,
                   'certificate_sha1': pin, 'native_installation_verified': False}
        # Same filesystem, atomic no-clobber publication to the local path.
        out.hardlink_to(image)
        return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for name in ('arm-zip', 'intel-zip', 'out', 'rcodesign', 'zapp', 'seven-zip', 'p12', 'password-file'):
        parser.add_argument(f'--{name}', required=True, type=lambda s: Path(s).absolute())
    args = parser.parse_args()
    try:
        version = public_version(ROOT)
        require(args.out.name == f'entropy-v{version}-macos-universal.dmg', 'unexpected output name')
        print(json.dumps(package(args.arm_zip, args.intel_zip, args.out,
                                 rcodesign=args.rcodesign, zapp=args.zapp, seven_zip=args.seven_zip,
                                 p12=args.p12, password=args.password_file, version=version,
                                 pin=release_pin()), sort_keys=True))
    except (ValueError, OSError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        print(f'Universal packaging stopped: {error}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
