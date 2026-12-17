#!/usr/bin/env python3
"""Select native test-artifact jobs; packaging remains owned by Build."""
import argparse
import json
import os

# One inventory for default and explicitly selected manual builds.
PLATFORMS = {
    'linux': dict(os='ubuntu-latest', kind='linux', artifact='entropy-linux',
                  binary='dist/test/*.AppImage', arch='x86_64'),
    'linux-aarch64': dict(os='ubuntu-24.04-arm', kind='linux', artifact='entropy-linux-aarch64',
                          binary='dist/test/*.AppImage', arch='aarch64'),
    'windows': dict(os='windows-latest', kind='windows', artifact='entropy-windows',
                    binary='target/release/entropy.exe'),
    'macos-arm64': dict(os='macos-15', kind='macos', artifact='entropy-macos-arm64',
                       binary='dist/macos/*.app.zip', target='aarch64-apple-darwin'),
    'macos-x86_64': dict(os='macos-15-intel', kind='macos', artifact='entropy-macos-x86_64',
                        binary='dist/macos/*.app.zip', target='x86_64-apple-darwin'),
}

# Linux ARM64 remains available for targeted tests. The release workflow has
# its own required ARM64 jobs and does not use this selector.
OPT_IN_PLATFORMS = {'linux-aarch64'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--platform', choices=('all', *PLATFORMS), default='all')
    args = parser.parse_args()
    if args.platform == 'all':
        rows = [row for name, row in PLATFORMS.items() if name not in OPT_IN_PLATFORMS]
    else:
        rows = [PLATFORMS[args.platform]]
    matrix = json.dumps({'include': rows}, separators=(',', ':'))
    if os.environ.get('GITHUB_OUTPUT'):
        with open(os.environ['GITHUB_OUTPUT'], 'a') as output:
            output.write('matrix=' + matrix + '\n')
    print(matrix)


if __name__ == '__main__':
    main()
