#!/usr/bin/env python3
"""Render or publish Entropy's cask from the public, verified Latest release.

The release workflow owns the call, after candidate publication/readback.
This command never builds the app, edits releases, or changes user settings.
"""
import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from release_candidate import BASE, CandidateError, GitHub, PUBLIC_VERSION, require, sha256

TAP = 'ergohaven/homebrew-tap'
CASK_PATH = f'repos/{TAP}/contents/Casks/entropy.rb'
IDENTITY = {'name': 'kissetfall', 'email': 'j@ergohaven.xyz'}


def version(tag):
    require(isinstance(tag, str) and tag.startswith('v') and PUBLIC_VERSION.fullmatch(tag[1:]),
            'expected a stable v0.* release tag')
    return tag[1:]


def render(tag, hashes):
    universal = 'universal' in hashes
    arch = '' if universal else '  arch arm: "arm64", intel: "x86_64"\n\n'
    digest = (f'  sha256 "{hashes["universal"]}"' if universal else
              f'  sha256 arm:   "{hashes["arm64"]}",\n         intel: "{hashes["x86_64"]}"')
    filename_arch = 'universal' if universal else '#{arch}'
    return '''cask "entropy" do
%s  version "%s"
%s

  url "https://github.com/ergohaven/entropy/releases/download/v#{version}/entropy-v#{version}-macos-%s.dmg"
  name "Entropy"
  desc "Configure programmable keyboards and input devices"
  homepage "https://github.com/ergohaven/entropy"

  depends_on :macos

  app "Entropy.app"

  caveats <<~EOS
    Entropy is self-signed and is not notarized by Apple.
    If macOS blocks the first launch, open System Settings > Privacy & Security
    and choose Open Anyway. Homebrew does not disable Gatekeeper or quarantine.
    Quit Entropy before upgrading. Existing layouts and settings are preserved.
  EOS
end
''' % (arch, version(tag), digest, filename_arch)


def published(api, tag):
    release = api.get(BASE + '/releases/latest')
    require(isinstance(release, dict) and release.get('tag_name') == tag and
            release.get('draft') is False and release.get('prerelease') is False and
            release.get('published_at') and release.get('author', {}).get('login') == 'kissetfall',
            'tag must be the public stable Latest release owned by kissetfall')
    rows = api.pages(f'{BASE}/releases/{release["id"]}/assets')
    prefix = f'entropy-{tag}-macos-'
    universal = prefix + 'universal.dmg'
    thin = [prefix + f'{arch}.dmg' for arch in ('arm64', 'x86_64')]
    seen = {row.get('name') for row in rows}
    require(not (universal in seen and seen.intersection(thin)), 'mixed universal and thin macOS release inventory')
    names = ['SHA256SUMS.txt'] + ([universal] if universal in seen else thin)
    assets = {}
    for name in names:
        matches = [row for row in rows if row.get('name') == name]
        require(len(matches) == 1, 'missing or duplicate macOS/checksum asset')
        row = matches[0]
        require(row.get('state') == 'uploaded' and type(row.get('size')) is int and
                0 < row['size'] <= 512 * 1024**2 and
                re.fullmatch(r'sha256:[0-9a-f]{64}', row.get('digest') or '') and
                row.get('uploader', {}).get('login') == 'kissetfall' and
                row.get('browser_download_url') == f'https://github.com/ergohaven/entropy/releases/download/{tag}/{name}',
                'invalid public release asset metadata')
        assets[name] = {key: row[key] for key in ('id', 'name', 'size', 'digest', 'browser_download_url')}
    return release['id'], assets


def verified_cask(api, tag):
    version(tag)
    identity = published(api, tag)
    assets = identity[1]
    with tempfile.TemporaryDirectory(prefix='entropy-homebrew-') as tmp:
        folder = Path(tmp)

        def download(row):
            path = folder / row['name']
            api.anonymous(row['browser_download_url'], path, row['size'])
            require(path.stat().st_size == row['size'] and 'sha256:' + sha256(path) == row['digest'],
                    'public asset bytes differ from GitHub digest/size')

        with ThreadPoolExecutor(max_workers=3) as pool:
            list(pool.map(download, assets.values()))
        checksums = {}
        for line in (folder / 'SHA256SUMS.txt').read_text(encoding='utf-8').splitlines():
            match = re.fullmatch(r'([0-9a-f]{64})  ([A-Za-z0-9_.-]+)', line)
            if match is None or match[2] in checksums:
                raise CandidateError('invalid or duplicate release checksum')
            checksums[match[2]] = match[1]
        hashes = {}
        for name in assets.keys() - {'SHA256SUMS.txt'}:
            arch = name.removeprefix(f'entropy-{tag}-macos-').removesuffix('.dmg')
            hashes[arch] = sha256(folder / name)
            require(checksums.get(name) == hashes[arch], 'DMG does not match published SHA256SUMS.txt')
    require(published(api, tag) == identity, 'Latest release or assets changed during verification')
    return render(tag, hashes), identity


def tap_request(api, path, method='GET', payload=None):
    """Narrow Contents API adapter; do not widen the release publisher's API scope."""
    require(path in (f'repos/{TAP}', CASK_PATH, CASK_PATH + '?ref=main'), 'untrusted tap API path')
    require(method == 'GET' or method == 'PUT' and path == CASK_PATH, 'unsupported tap mutation')
    argv = ['gh', 'api', path, '--hostname', 'github.com', '--method', method,
            '-H', 'Accept: application/vnd.github+json', '-H', 'X-GitHub-Api-Version: 2022-11-28']
    data = None
    if payload is not None:
        argv += ['--input', '-']
        data = json.dumps(payload).encode()
    try:
        result = subprocess.run(argv, input=data, capture_output=True, env=api.env, timeout=60, check=False)
    except (OSError, subprocess.SubprocessError):
        raise CandidateError('tap transport failed (details redacted)') from None
    if result.returncode:
        if method == 'GET' and path == CASK_PATH + '?ref=main' and b'(HTTP 404)' in result.stderr:
            return None
        raise CandidateError('tap request failed (details redacted)')
    return json.loads(result.stdout)


def content(row):
    require(isinstance(row, dict) and row.get('type') == 'file' and row.get('path') == 'Casks/entropy.rb'
            and row.get('encoding') == 'base64', 'invalid tap cask response')
    return base64.b64decode(''.join(row['content'].split()), validate=True).decode('utf-8')


def publish(api, tag, text, release_identity):
    repository = tap_request(api, f'repos/{TAP}')
    if not isinstance(repository, dict) or repository.get('full_name') != TAP or repository.get('private') is not False or repository.get('default_branch') != 'main':
        raise CandidateError('tap must be public with default branch main')
    current = tap_request(api, CASK_PATH + '?ref=main')
    if current is not None:
        previous = content(current)
        if previous == text:
            return 'unchanged'
        match = re.search(r'^  version "([^"]+)"$', previous, re.MULTILINE)
        if match is None:
            raise CandidateError('unknown existing cask version')
        old = version('v' + match[1])
        number = lambda value: tuple(int(part) for part in (value.split('.') + ['0'])[:3])
        require(number(old) < number(version(tag)), 'refusing cask rollback or same-version replacement')
    payload = dict(message=f'Update Entropy to {tag}', content=base64.b64encode(text.encode()).decode(),
                   branch='main', author=IDENTITY, committer=IDENTITY)
    if current is not None:
        payload['sha'] = current['sha']  # Contents API rejects a concurrent cask edit.
    require(published(api, tag) == release_identity, 'Latest changed before tap update')
    require(api.get('user').get('login') == 'kissetfall', 'tap mutation actor must be kissetfall')
    result = tap_request(api, CASK_PATH, 'PUT', payload)
    stored = tap_request(api, CASK_PATH + '?ref=main')
    if not isinstance(result, dict) or not isinstance(stored, dict):
        raise CandidateError('missing tap cask readback')
    require(content(stored) == text and stored.get('sha') == result.get('content', {}).get('sha'),
            'tap cask readback mismatch')
    return 'published'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--tag', required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--output', type=Path, help='write a new local cask; no remote writes')
    mode.add_argument('--publish', action='store_true', help='update ergohaven/homebrew-tap on main')
    args = parser.parse_args()
    try:
        api = GitHub()
        text, identity = verified_cask(api, args.tag)
        if args.publish:
            status = publish(api, args.tag, text, identity)
        else:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            with args.output.open('x', encoding='utf-8') as stream:
                stream.write(text)
            status = 'rendered locally; no remote writes'
        print(f'homebrew: {args.tag}: {status}; public macOS images and checksums verified')
        return 0
    except CandidateError as error:
        print(f'homebrew: {error}', file=sys.stderr)
    except Exception:
        print('homebrew: validation/transport failed (details redacted)', file=sys.stderr)
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
