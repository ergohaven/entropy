#!/usr/bin/env python3
"""Run one fixed release gate on its native host and retain its local receipt."""
import argparse
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile

import release_candidate as rc


def run_gate(gate, identity, work, run, env):
    """Use the production packagers; return the exact bytes admitted by this gate."""
    version, tag = identity['version'], identity['tag']
    if gate.startswith('nix-'):
        system = gate.removeprefix('nix-') + '-linux'
        if system == 'x86_64-linux':
            run('nix', 'fmt', '--', '--ci')
        for group, name in (('checks', 'module-eval'), ('checks', 'home-manager-module-eval'),
                            ('packages', 'entropy'), ('packages', 'entropy-ibus-engine')):
            run('nix', 'build', '--print-build-logs', '--out-link', str(work / name),
                f'.#{group}.{system}.{name}')
        run(str(work / 'entropy-ibus-engine/libexec/entropy-ibus-engine'), '--entropy-check')
        run('nix', 'flake', 'check', '--print-build-logs')
        return {}, None
    if gate.endswith('-packages'):
        # docker:repro owns this scratch tree and replaces it on entry. Refuse
        # old paths instead of letting that script remove someone else's build.
        repro = rc.checked_path(rc.ROOT / 'target/repro')
        rc.require(not repro.exists(), 'requires a fresh checkout without target/repro')
        for key in ('DOCKER_IMAGE_READY', 'SOURCE_DATE_EPOCH', 'DIST', 'VERSION'):
            env.pop(key, None)
        run('task', 'docker:repro')
        arch = gate.split('-')[1]
        packages = repro / 'a/linux'
        run('bash', 'scripts/glibc_baseline.sh', 'target/release/entropy')
        run('bash', 'scripts/test_linux_packages.sh', str(packages))
        run('bash', 'scripts/test_linux_install.sh', str(packages))
        assets = {}
        inventory = rc.files(packages)
        for name in sorted(rc.local_gate_assets(gate, tag)):
            extension = next(ext for ext in ('.AppImage', '.deb', '.rpm', '.pkg.tar.zst') if name.endswith(ext))
            matches = [p for n, p in inventory.items() if n.endswith(extension)]
            rc.require(len(matches) == 1, 'release package inventory mismatch')
            assets[name] = matches[0]
        rc.require(len(inventory) == len(assets), 'unexpected package output')
        appimage = assets[f'entropy-{tag}-{arch}.AppImage']
        rc.require(appimage.name == f'entropy-{tag}-{arch}.AppImage', 'wrong AppImage name')
        run('xvfb-run', '-a', '-s', '-screen 0 1280x900x24 -nolisten tcp', 'dbus-run-session', '--',
            sys.executable, 'scripts/verify_linux_appimage.py', '--artifact', str(appimage),
            '--version', version, '--arch', arch, '--output', str(work / 'smoke'))
        smoke = rc.load_json((work / 'smoke/smoke.json').read_bytes())
        rc.require(smoke.get('appimage_sha256') == rc.sha256(appimage), 'AppImage changed after startup check')
        return assets, None
    if gate == 'linux-x86_64-native':
        for test in ('test_verify_sha256.sh', 'test_build_linux_appimage.sh', 'test_update_appimagetool_pin.sh',
                     'test_toolchain_pins.sh', 'test_pkg_version.sh'):
            run('bash', 'scripts/' + test)
        run('cargo', 'test', '--locked', '--all-targets')
        return {}, None
    if gate.startswith('windows-'):
        target = 'x86_64-pc-windows-msvc'
        run('cargo', 'build', '--locked', '--release', '--bin', 'entropy', '--target', target)
        for test in ('app::background_startup::tests', 'ui_textures::tests',
                     'app::text_expander_emoji::texture_memory_tests', 'startup_preview_reuses_one_texture_across_revisions',
                     'app::standby_background', 'app::entlayout::backup_durability::tests',
                     'app::layout_indicator_window::tests', 'hid::hid_proxy::tests', 'qmk_hid_host::qa_followup_shared_output'):
            run('cargo', 'test', '--locked', '--target', target, '--all-targets', test, '--', '--test-threads=1')
        binary = Path(env['CARGO_TARGET_DIR']) / target / 'release/entropy.exe'
        return {f'entropy-{tag}-windows-x86_64.exe': binary}, None
    target = rc.ARCHES[gate.removeprefix('macos-').removesuffix('-native')]
    rc.require(not rc.checked_path(rc.ROOT / 'dist/macos').exists(), 'requires fresh dist/macos for native qualification')
    env['TARGET'] = target
    env.pop('SKIP_BUILD', None)
    env.pop('ENTROPY_TEST_DMG', None)
    env.pop('VERSION', None)
    env['APP_NAME'] = 'Entropy'
    env['BUNDLE_ID'] = 'com.ergohaven.entropy'
    env['CODESIGN_IDENTITY'] = '-'
    binary = Path(env['CARGO_TARGET_DIR']) / target / 'release/entropy'
    run(sys.executable, 'scripts/test_macos_packaging.py', '-v')
    run('bash', 'scripts/test_macos_stable_signing.sh')
    run('bash', 'scripts/build_macos_app.sh')
    env['ENTROPY_TEST_DMG'] = str(rc.ROOT / f'dist/macos/entropy-{tag}-macos-{platform.machine()}.dmg')
    run(sys.executable, 'scripts/test_macos_packaging.py', 'NativeDMG', '-v')
    run('cargo', 'nextest', 'run', '--locked', '--all-targets', '--test-threads', '4', '--no-fail-fast')
    return {}, rc.sha256(rc.checked_path(binary))


def qualify(gate, output, source_sha, env=None):
    env = dict(os.environ if env is None else env)
    identity = rc.context(env, local=True)
    rc.require(re.fullmatch('[0-9a-f]{40}', source_sha) and source_sha == identity['source_sha'],
               'qualification checkout is not the requested commit')
    rc.require(gate in rc.LOCAL_GATES, 'unknown local gate')
    system = 'Linux' if not gate.startswith(('macos-', 'windows-')) else ('Darwin' if gate.startswith('macos-') else 'Windows')
    arch = gate.split('-')[1]
    machine = {'amd64': 'x86_64', 'arm64': 'aarch64' if system == 'Linux' else 'arm64'}.get(
        platform.machine().lower(), platform.machine().lower())
    rc.require(platform.system() == system and machine == arch, 'gate requires its matching native OS/architecture')
    if system == 'Darwin':
        translated = subprocess.run(['/usr/sbin/sysctl', '-in', 'sysctl.proc_translated'], capture_output=True)
        rc.require(translated.stdout.strip() != b'1', 'Rosetta is not native Intel qualification')
    for key in list(env):
        if any(part in key.upper() for part in ('TOKEN', 'PASSWORD', 'SECRET', 'CERTIFICATE', 'SIGNING')):
            env.pop(key)
    target = Path(env.get('CARGO_TARGET_DIR', str(rc.ROOT / 'target')))
    env['CARGO_TARGET_DIR'] = str(rc.checked_path(rc.ROOT / target))
    output = rc.fresh(output, rc.ROOT)
    with tempfile.TemporaryDirectory(prefix='.local-qualification-', dir=output.parent) as tmp:
        work = Path(tmp).resolve()
        result = work / 'result'
        result.mkdir(mode=0o700)
        log = result / (gate + '.log')
        with log.open('xb') as stream:
            def run(*argv):
                stream.write((repr(argv) + '\n').encode())
                stream.flush()
                print(f'{gate}: {argv[0]} {argv[1]}', flush=True)
                subprocess.run(argv, cwd=rc.ROOT, env=env, stdout=stream, stderr=subprocess.STDOUT, check=True)
            sources, binary_sha256 = run_gate(gate, identity, work, run, env)
        rc.require(rc.context(env, local=True) == identity, 'checkout changed during qualification')
        rc.require(set(sources) == rc.local_gate_assets(gate, identity['tag']), 'qualification output inventory mismatch')
        digests = {}
        for name, source in sources.items():
            src = rc.checked_path(source)
            rc.require(src.is_file() and 0 < src.stat().st_size <= rc.MAX_FILE, 'invalid release output')
            dest = result / 'assets' / name
            dest.parent.mkdir(exist_ok=True)
            digests[name] = rc.sha256(src)
            shutil.copyfile(src, dest)
            rc.require(rc.sha256(dest) == digests[name], 'release output changed during staging')
        proof = dict(schema=1, gate=gate, source_sha=source_sha, tree=identity['tree'],
                     exit_code=0, log_sha256=rc.sha256(log), assets=digests)
        if binary_sha256:
            proof['binary_sha256'] = binary_sha256
        rc.json_write(result / (gate + '.json'), proof)
        result.rename(output)
    return digests


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('gate', choices=rc.LOCAL_GATES)
    parser.add_argument('--source-sha', required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    try:
        qualify(args.gate, args.output, args.source_sha)
        print(f'Qualified {args.gate}: {args.output}')
        return 0
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f'Local qualification failed: {error if isinstance(error, rc.CandidateError) else type(error).__name__}',
              file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
