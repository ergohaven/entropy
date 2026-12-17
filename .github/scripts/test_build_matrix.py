"""Offline contracts for the manual artifact matrix (stdlib only)."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SELECTOR = ROOT / '.github/scripts/build_matrix.py'
PLATFORMS = ('linux', 'linux-aarch64', 'windows', 'macos-arm64', 'macos-x86_64')
EXPECTED = [
    dict(os='ubuntu-latest', kind='linux', artifact='entropy-linux',
         binary='dist/test/*.AppImage', arch='x86_64'),
    dict(os='ubuntu-24.04-arm', kind='linux', artifact='entropy-linux-aarch64',
         binary='dist/test/*.AppImage', arch='aarch64'),
    dict(os='windows-latest', kind='windows', artifact='entropy-windows',
         binary='target/release/entropy.exe'),
    dict(os='macos-15', kind='macos', artifact='entropy-macos-arm64',
         binary='dist/macos/*.app.zip', target='aarch64-apple-darwin'),
    dict(os='macos-15-intel', kind='macos', artifact='entropy-macos-x86_64',
         binary='dist/macos/*.app.zip', target='x86_64-apple-darwin'),
]


class BuildMatrixTests(unittest.TestCase):
    def run_selector(self, *args, **env):
        self.assertTrue(SELECTOR.is_file(), 'manual build matrix selector is missing')
        clean = {key: value for key, value in os.environ.items()
                 if key not in ('GITHUB_OUTPUT', 'GITHUB_STEP_SUMMARY')}
        return subprocess.run([sys.executable, str(SELECTOR), *args], cwd=ROOT,
                              env=dict(clean, **env), text=True, capture_output=True)

    def test_default_and_explicit_all_exclude_opt_in_linux_arm64(self):
        normal = [row for row in EXPECTED if row['artifact'] != 'entropy-linux-aarch64']
        self.assertEqual(len(normal), 4)
        for args in ((), ('--platform', 'all')):
            with self.subTest(args=args):
                result = self.run_selector(*args)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(result.stdout), {'include': normal})

    def test_each_platform_emits_only_its_own_row(self):
        self.assertEqual(len(PLATFORMS), len(EXPECTED))
        for platform, row in zip(PLATFORMS, EXPECTED):
            with self.subTest(platform=platform):
                result = self.run_selector('--platform', platform)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(result.stdout), {'include': [row]})

    def test_github_output_appends_one_compact_matrix_without_clobbering(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / 'output'
            output.write_text('existing=value\n')
            result = self.run_selector('--platform', 'macos-arm64', GITHUB_OUTPUT=str(output))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout), {'include': [EXPECTED[PLATFORMS.index('macos-arm64')]]})
            self.assertEqual(output.read_text(), 'existing=value\nmatrix=' + result.stdout)
            self.assertEqual(len(result.stdout.splitlines()), 1)

    def test_invalid_input_fails_without_emitting_or_overwriting_a_matrix(self):
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / 'output'
            output.write_text('existing=value\n')
            for platform in ('', 'macos', 'macos_arm64', 'MACOS-ARM64', ' all ',
                             'linux,windows', 'all\nmatrix=untrusted', '$(false)'):
                with self.subTest(platform=platform):
                    result = self.run_selector('--platform', platform, GITHUB_OUTPUT=str(output))
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertIn('invalid choice', result.stderr)
                    self.assertEqual(result.stdout, '')
                    self.assertEqual(output.read_text(), 'existing=value\n')


if __name__ == '__main__':
    unittest.main()
