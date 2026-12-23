#!/usr/bin/env python3
"""Focused regressions for the Linux-host universal DMG packager."""
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

import package_macos_universal as package


def thin(cpu, body=b'input'):
    return struct.pack('<8I', 0xFEEDFACF, cpu, 0, 2, 0, 0, 0, 0) + body


def universal(arm, intel):
    return (struct.pack('>12I', 0xCAFEBABE, 2,
                        package.ARM64, 0, 48, len(arm), 0,
                        package.INTEL, 0, 48 + len(arm), len(intel), 0)
            + arm + intel)


class UniversalPackage(unittest.TestCase):
    def test_openssl_can_read_legacy_certificate_without_exporting_private_key(self):
        def openssl(*args):
            return subprocess.check_output(['/usr/bin/openssl', *map(str, args)],
                                           stderr=subprocess.PIPE)

        with tempfile.TemporaryDirectory() as temp:
            work = Path(temp)
            pw, key, pem, container = (work / name for name in ('pass', 'key', 'cert', 'identity.p12'))
            pw.write_text('fixture only\n')
            openssl('req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                    '-subj', '/CN=Legacy fixture', '-keyout', key, '-out', pem)
            openssl('pkcs12', '-export', '-legacy', '-keypbe', 'PBE-SHA1-3DES',
                    '-certpbe', 'PBE-SHA1-RC2-40', '-inkey', key, '-in', pem,
                    '-out', container, '-passout', f'file:{pw}')
            expected = openssl('x509', '-in', pem, '-outform', 'DER')
            self.assertEqual(package.read_certificate(container, pw), expected)
            pw.write_text('wrong\n')
            with self.assertRaisesRegex(ValueError, 'pkcs12 failed'):
                package.read_certificate(container, pw)

    def test_exact_mach_o_inputs_survive_combination(self):
        arm, intel = thin(package.ARM64), thin(package.INTEL)
        self.assertEqual(package.slices(universal(arm, intel)),
                         {package.ARM64: arm, package.INTEL: intel})

    def test_mislabeled_or_missing_slice_is_rejected(self):
        arm = thin(package.ARM64)
        for data in (arm, universal(arm, arm), universal(arm, thin(package.INTEL))[:-1]):
            with self.subTest(data=data), self.assertRaises(ValueError):
                package.slices(data)

    def test_requirement_matches_current_native_format(self):
        pin = '50b8a2614631d0ee1705213d19d07a52c921d665'
        self.assertEqual(package.requirements(pin).hex(),
                         'fade0c0100000064000000010000000300000014'
                         'fade0c0000000050000000010000000600000004ffffffff00000014'
                         '50b8a2614631d0ee1705213d19d07a52c921d665'
                         '0000000200000015636f6d2e6572676f686176656e2e656e74726f7079000000')


if __name__ == '__main__':
    unittest.main()
