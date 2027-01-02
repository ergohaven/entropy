#!/usr/bin/env python3
"""Exercise the PowerShell packager on Linux with Cargo and ISCC stand-ins."""
import hashlib
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
PWSH = os.environ.get('PWSH') or shutil.which('pwsh')


@unittest.skipUnless(PWSH and os.name == 'posix', 'needs pwsh and POSIX packaging test tools')
class WindowsBuild(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix='entropy-windows-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for name in ('scripts', 'installer', 'tools'):
            (self.root / name).mkdir()
        for name in ('scripts/build_windows_installer.ps1', 'installer/entropy.iss'):
            shutil.copyfile(ROOT / name, self.root / name)
        self.fixture = self.root / 'prebuilt input.exe'
        self.fixture.write_bytes(self.pe(0x8664))
        self.digest = hashlib.sha256(self.fixture.read_bytes()).hexdigest()
        self.calls = self.root / 'cargo.calls'
        self.env = dict(os.environ, PATH=f'{self.root / "tools"}:{os.environ["PATH"]}',
                        CARGO_TARGET_DIR=str(self.root / 'shared target'), FIXTURE=str(self.fixture))
        self.tool('cargo', '''printf '%s\n' "$*" >> cargo.calls
mkdir -p "$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release"
cp "$FIXTURE" "$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/entropy.exe"''')
        self.tool('ISCC.exe', '''[[ "$1" == -dMyAppVersion=0.8 ]]
[[ "$2" == -dMyAppBinary=* ]]
[[ "$3" == -o* ]]
[[ "$4" == installer/entropy.iss || "$4" == */installer/entropy.iss ]]
[[ "${FAIL_PACKAGING:-0}" == 0 ]] || exit 23
cp "${2#*=}" "${3#-o}/entropy-setup-0.8.exe"''')

    def tool(self, name, body):
        path = self.root / 'tools' / name
        path.write_text('#!/bin/bash\nset -eu\n' + body + '\n')
        path.chmod(0o755)

    @staticmethod
    def pe(machine):
        data = bytearray(512)
        data[:2] = b'MZ'
        struct.pack_into('<I', data, 0x3c, 0x80)
        struct.pack_into('<4sHHIIIHHH', data, 0x80, b'PE\0\0', machine, 1, 0, 0, 0, 240, 2, 0x20b)
        return data

    def run_script(self, *args: str, **env: str):
        assert PWSH is not None
        return subprocess.run([PWSH, '-NoProfile', '-File', str(self.root / 'scripts/build_windows_installer.ps1'),
                               '-Version', '0.8', '-Target', 'x86_64-pc-windows-msvc', *args],
                              cwd=self.root, env={**self.env, **env}, text=True, capture_output=True)

    def test_build_portable_once_in_shared_cargo_target(self):
        result = self.run_script('-Portable')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.calls.read_text().splitlines(),
                         ['build --release --locked --target x86_64-pc-windows-msvc --bin entropy'])
        self.assertEqual((self.root / 'dist/entropy-v0.8-windows-x86_64.exe').read_bytes(), self.fixture.read_bytes())

    def test_installer_retry_reuses_same_binary(self):
        args = ('-FromBinary', str(self.fixture), '-BinarySha256', self.digest)
        failed = self.run_script(*args, FAIL_PACKAGING='1')
        self.assertNotEqual(failed.returncode, 0)
        self.assertIn('exit code 23', failed.stderr)
        self.assertFalse((self.root / 'dist/entropy-setup-0.8.exe').exists())
        result = self.run_script(*args)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((self.root / 'dist/entropy-setup-0.8.exe').read_bytes(), self.fixture.read_bytes())
        self.assertFalse(self.calls.exists())

    def test_rejects_bad_hash_and_wrong_pe_architecture_without_cargo(self):
        for machine, error in ((0x8664, 'SHA-256 mismatch'), (0xaa64, 'Expected a Windows x86_64 PE executable')):
            with self.subTest(machine=machine):
                self.fixture.write_bytes(self.pe(machine))
                digest = '0' * 64 if machine == 0x8664 else hashlib.sha256(self.fixture.read_bytes()).hexdigest()
                result = self.run_script('-Portable', '-FromBinary', str(self.fixture), '-BinarySha256', digest)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(error, result.stderr)
                self.assertFalse(self.calls.exists())
        self.assertFalse((self.root / 'dist/entropy-v0.8-windows-x86_64.exe').exists())


if __name__ == '__main__':
    unittest.main()
