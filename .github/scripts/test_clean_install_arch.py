"""Exercise the Arch install owner's fail-closed pacman retry without Docker."""

import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

GUEST = Path(__file__).resolve().parents[2] / 'scripts/test_linux_install_guest.sh'
LANDLOCK = 'the Landlock ruleset could not be applied: Operation not permitted'


class ArchCleanInstallTests(unittest.TestCase):
    def test_only_container_landlock_errors_get_a_filesystem_only_retry(self):
        src = GUEST.read_text()
        bodies = []
        for name in ('run_quiet', 'run_arch_pacman'):
            match = re.search(rf'(?ms)^{name}\(\) \{{\n.*?^\}}', src)
            if match is None:
                self.fail(f'missing shell function: {name}')
            bodies.append(match.group())
        fixture = '\n'.join(bodies)
        self.assertEqual(fixture.count('/.dockerenv'), 1)
        fixture = fixture.replace('/.dockerenv', '"$CONTAINER_MARKER"')
        fixture += r'''
        pacman() {
            printf '%s\n' "$*" >> "$ARGS_FILE"
            if [[ "$1" == --disable-sandbox-filesystem ]]; then
                return "$RETRY_EXIT"
            fi
            printf '%s\n' "$FIRST_MESSAGE" >&2
            return "$FIRST_EXIT"
        }
        run_arch_pacman "$@"
        '''
        cases = (
            (True, '', 0, 0, False, 0),
            (True, LANDLOCK, 1, 0, True, 0),
            (True, LANDLOCK, 1, 2, True, 1),
            (False, LANDLOCK, 1, 0, False, 1),
            (True, 'invalid or corrupted package (PGP signature)', 1, 0, False, 1),
        )
        for args in (('-Sy', '--noconfirm'), ('-U', '--noconfirm', '/pkg/entropy.pkg.tar.zst')):
            for inside, message, first_exit, retry_exit, twice, status in cases:
                with self.subTest(args=args, inside=inside, message=message, retry_exit=retry_exit):
                    with tempfile.TemporaryDirectory() as temp:
                        marker, argfile = Path(temp, 'container'), Path(temp, 'args')
                        if inside:
                            marker.touch()
                        result = subprocess.run(
                            ['bash', '-euo', 'pipefail', '-c', fixture, 'fixture', *args],
                            capture_output=True, text=True, timeout=5,
                            env={**os.environ, 'CONTAINER_MARKER': str(marker), 'ARGS_FILE': str(argfile),
                                 'FIRST_MESSAGE': message, 'FIRST_EXIT': str(first_exit),
                                 'RETRY_EXIT': str(retry_exit)},
                        )
                        self.assertEqual(result.returncode, status, result.stderr)
                        original = ' '.join(args)
                        expected = [original, '--disable-sandbox-filesystem ' + original] if twice else [original]
                        self.assertEqual(argfile.read_text().splitlines(), expected)
                        if message and not twice:
                            self.assertIn(message, result.stderr)


if __name__ == '__main__':
    unittest.main()
