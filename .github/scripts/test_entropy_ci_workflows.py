"""Guard the Entropy CI selection/proof wiring without third-party packages."""
from pathlib import Path
import os
import re
import textwrap
from unittest.mock import patch
import unittest
import json

ROOT = Path(__file__).resolve().parents[2]

WINDOWS_RELEASE_EXPORT = '''
      - name: Stage qualified Windows release artifact
        if: matrix.kind == 'windows'
        shell: bash
        run: |
          tag="v$(sh scripts/public_version.sh)"
          mkdir -p dist/release
          cp target/release/entropy.exe "dist/release/entropy-${tag}-windows-x86_64.exe"
      - name: Upload qualified Windows release artifact
        if: matrix.kind == 'windows'
        uses: actions/upload-artifact@v7
        with:
          name: release-assets-windows-latest
          path: dist/release/*
          if-no-files-found: error
          retention-days: 14
'''

LINUX_RELEASE_EXPORT = '''
      - name: Stage qualified Linux release artifacts
        run: |
          prefix="entropy-v$(sh scripts/public_version.sh)"
          scripts/glibc_baseline.sh target/release/entropy
          mkdir -p dist/release
          cp "dist/linux/$prefix-x86_64.AppImage" dist/release/
          cp dist/linux/*.deb "dist/release/$prefix-amd64.deb"
          cp dist/linux/*.rpm "dist/release/$prefix-x86_64.rpm"
          cp dist/linux/*.pkg.tar.zst "dist/release/$prefix-x86_64.pkg.tar.zst"
      - name: Upload qualified Linux release artifacts
        uses: actions/upload-artifact@v7
        with:
          name: release-assets-ubuntu-latest
          path: dist/release/*
          if-no-files-found: error
          retention-days: 14
      - name: Install isolated AppImage startup check dependencies
        run: sudo apt-get install -y --no-install-recommends xvfb x11-utils dbus-x11 desktop-file-utils python3-pil libegl1 libgl1 libxcb-render0 libxcb-shape0 libxcb-xfixes0 libxkbcommon-x11-0
      - name: Verify the exact release AppImage starts
        timeout-minutes: 3
        run: xvfb-run -a -s '-screen 0 1280x900x24 -nolisten tcp' dbus-run-session -- /usr/bin/python3 scripts/verify_linux_appimage.py --artifact "dist/linux/entropy-v$(sh scripts/public_version.sh)-x86_64.AppImage" --version "$(sh scripts/public_version.sh)" --output "$RUNNER_TEMP/appimage-startup"
      - name: Retain isolated AppImage startup evidence
        uses: actions/upload-artifact@v7
        with:
          name: linux-release-startup
          path: |
            ${{ runner.temp }}/appimage-startup/smoke.json
            ${{ runner.temp }}/appimage-startup/startup.png
          if-no-files-found: error
          retention-days: 14
'''


def workflow(name):
    return (ROOT / '.github/workflows' / name).read_text()


def job(text, name):
    match = re.search(r'^  ' + re.escape(name) + r':\n(.*?)(?=^  [\w-]+:|\Z)', text, re.M | re.S)
    if match is None:
        raise AssertionError('Missing owning job: ' + name)
    return match.group(1)


class EntropyCIContract(unittest.TestCase):
    def test_build_preserves_direct_main_push_validation(self):
        text = workflow('build.yml')
        self.assertIn('push:\n    branches: [main]', text)
        self.assertNotIn('disabled-auto-build', text)

    def test_ordinary_build_only_dispatches_the_artifact_matrix(self):
        text = workflow('build.yml')
        self.assertRegex(text, r'(?m)^  pull_request:\n    branches: \[main, rynk\]$')
        self.assertIn('  workflow_dispatch:', text)
        self.assertNotIn('workflow_call:', text)
        owner = job(text, 'build')
        self.assertIn("if: github.event_name == 'workflow_dispatch'", owner)
        self.assertIn('needs: plan', owner)
        self.assertIn('matrix: ${{ fromJSON(needs.plan.outputs.matrix) }}', owner)
        for command in ('cargo test', 'cargo nextest', 'docker:', 'nix ', 'test_macos',
                        'ci_policy.py', 'setup-task', 'secrets.'):
            self.assertNotIn(command, owner)
        self.assertNotIn('include:', owner)  # Inventory belongs to build_matrix.py.
        self.assertIn('scripts/build_linux_appimage.sh "test-${GITHUB_SHA:0:8}"', owner)
        self.assertIn('cargo build --release --locked --bin entropy', owner)
        self.assertIn('TARGET="${{ matrix.target }}" scripts/build_macos_app.sh', owner)
        self.assertIn('if-no-files-found: error', owner)
        self.assertEqual(owner.count('cargo build'), 1)

    def test_source_events_keep_only_cheap_workflow_checks(self):
        text = workflow('build.yml')
        self.assertEqual(set(re.findall(r'^  ([a-z-]+):$', text.split('jobs:\n')[1], re.M)),
                         {'contracts', 'plan', 'build'})
        owner = job(text, 'contracts')
        self.assertIn("if: github.event_name != 'workflow_dispatch'", owner)
        self.assertIn("python3 -m unittest discover -s .github/scripts -p 'test_*.py' -v", owner)
        for command in ('cargo ', 'nix ', 'docker:', 'ci_policy.py'):
            self.assertNotIn(command, owner)

    def test_manual_build_platform_choice_feeds_only_the_matrix_planner(self):
        text = workflow('build.yml')
        dispatch = text.split('  workflow_dispatch:\n', 1)[1].split('  push:', 1)[0]
        self.assertIn('    inputs:\n      platform:\n', dispatch)
        self.assertIn('        type: choice\n', dispatch)
        self.assertIn('        default: all\n', dispatch)
        self.assertIn('        required: true\n', dispatch)
        self.assertEqual(re.findall(r'^          - (.+)$', dispatch, re.M),
                         ['all', 'linux', 'linux-aarch64', 'windows', 'macos-arm64', 'macos-x86_64'])
        plan = job(text, 'plan')
        self.assertIn("if: github.event_name == 'workflow_dispatch'", plan)
        self.assertIn('runs-on: ubuntu-latest', plan)
        self.assertIn('matrix: ${{ steps.select.outputs.matrix }}', plan)
        self.assertIn('persist-credentials: false', plan)
        self.assertIn('      - id: select\n', plan)
        self.assertIn("BUILD_PLATFORM: ${{ inputs.platform || 'all' }}", plan)
        self.assertIn('run: python3 .github/scripts/build_matrix.py --platform "$BUILD_PLATFORM"', plan)
        for command in ('cargo ', 'nix ', 'docker:', 'ci_policy.py', 'secrets.', 'unittest'):
            self.assertNotIn(command, plan)
        self.assertEqual(text.count('inputs.platform'), 1)

    def test_manual_build_and_source_contract_steps_are_preserved_byte_for_byte(self):
        # Frozen from c9ba31be8be144af2b718e7ac47c179079a065e5 before platform selection.
        import hashlib
        text = workflow('build.yml')
        steps = job(text, 'build').split('    steps:\n', 1)[1]
        # Reverse only the AppImage name gaining the matrix architecture
        # (x86_64 or aarch64); every other byte stays frozen.
        per_arch = '"dist/test/entropy-test-${GITHUB_SHA:0:8}-${{ matrix.arch }}.AppImage"'
        self.assertEqual(steps.count(per_arch), 1)
        steps = steps.replace(per_arch, '"dist/test/entropy-test-${GITHUB_SHA:0:8}-x86_64.AppImage"', 1)
        self.assertEqual(hashlib.sha256(steps.encode()).hexdigest(),
                         'f8db7c15d11f240762a11c0674b0587407b250ceabf728fb7aab74c83080112d')
        self.assertEqual(hashlib.sha256(job(text, 'contracts').encode()).hexdigest(),
                         '62c3d1b6859471c6cf87a5de18da43614c10cbf2368b887f42a750bc7bdd6254')

    def test_source_contract_checkout_keeps_full_history_without_credentials(self):
        for filename, name in (('build.yml', 'contracts'), ('release-validation.yml', 'plan'), ('nix.yml', 'plan')):
            with self.subTest(workflow=filename, job=name):
                owner = job(workflow(filename), name)
                checkout = re.search(r'      - uses: actions/checkout@[^\n]+\n(.*?)(?=      - |\Z)', owner, re.S)
                if checkout is None:
                    self.fail('Missing source-contract checkout')
                self.assertIn('          fetch-depth: 0\n', checkout.group(1))
                self.assertIn('          persist-credentials: false\n', checkout.group(1))

    def test_full_validation_and_nix_are_release_only_reusable_workflows(self):
        gate = "if: (github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v0.')) || (github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' && github.event.inputs.prepare_release == 'true')"
        for filename in ('release-validation.yml', 'nix.yml'):
            text = workflow(filename)
            self.assertIn('on:\n  workflow_call:\n', text)
            for trigger in ('workflow_dispatch:', 'pull_request:', '  push:'):
                self.assertNotIn(trigger, text)
            owner = job(text, 'plan')
            self.assertIn(gate, owner)
            self.assertIn("run: 'true'", owner)
            self.assertIn('unittest discover', owner)
            self.assertNotIn('ci_policy.py plan', owner)
            self.assertNotIn('secrets.', owner)

    def test_release_requires_full_validation_and_nix_before_publication(self):
        release = workflow('release.yml')
        for name, filename in [('validate', 'release-validation.yml'), ('nix', 'nix.yml')]:
            owner = job(release, name)
            self.assertIn("if: needs.plan.outputs.prepare == 'true'", owner)
            self.assertIn('needs: plan', owner)
            self.assertIn('uses: ./.github/workflows/' + filename, owner)
            self.assertNotIn('secrets:', owner)
        self.assertIn('needs: [plan, build, validate, nix]', job(release, 'candidate'))
        self.assertIn('release_candidate.py pack', job(release, 'candidate'))
        self.assertIn('needs: plan', job(release, 'release'))
        self.assertIn('release_candidate.py fetch', job(release, 'release'))

    def test_release_workers_are_preserved_byte_for_byte(self):
        baseline = json.loads((ROOT / '.github/scripts/fixtures/release_validation_workers.json').read_text())
        self.assertEqual(set(baseline['workers']), {'release-validation.yml', 'nix.yml'})
        self.assertEqual(set(baseline['workers']['release-validation.yml']), {'build', 'container', 'packages'})
        self.assertEqual(set(baseline['workers']['nix.yml']), {'flake'})
        import hashlib
        for filename, jobs in baseline['workers'].items():
            for name, digest in jobs.items():
                with self.subTest(workflow=filename, job=name):
                    actual = job(workflow(filename), name)
                    # Reverse only the two new copy/upload additions; preserve
                    # the immutable hashes of every original worker command.
                    if filename == 'release-validation.yml' and name in ('build', 'container'):
                        addition = WINDOWS_RELEASE_EXPORT if name == 'build' else LINUX_RELEASE_EXPORT
                        self.assertEqual(actual.count(addition), 1)
                        actual = actual.replace(addition, '', 1)
                    self.assertEqual(hashlib.sha256(actual.encode()).hexdigest(), digest)

    def test_build_gates_all_expensive_owners(self):
        text = workflow('release-validation.yml')
        for name in ('build', 'container', 'packages', 'container-aarch64', 'packages-aarch64'):
            with self.subTest(job=name):
                owner = job(text, name)
                self.assertIn("needs.plan.outputs.run == 'true'", owner)
                self.assertIn('needs:', owner)
        self.assertIn('needs: [plan, container]', job(text, 'packages'))
        self.assertIn('needs: [plan, container-aarch64]', job(text, 'packages-aarch64'))

    def test_linux_aarch64_mirrors_the_container_owner_on_native_arm(self):
        text = workflow('release-validation.yml')
        owner = job(text, 'container-aarch64')
        self.assertIn('runs-on: ubuntu-24.04-arm', owner)
        self.assertIn('run: task docker:repro', owner)
        self.assertIn('cp target/repro/a/linux/* dist/linux/', owner)
        self.assertIn('scripts/test_linux_packages.sh', owner)
        self.assertIn('name: entropy-linux-packages-aarch64', owner)
        self.assertIn('name: release-assets-ubuntu-24.04-arm', owner)
        self.assertIn('scripts/verify_linux_appimage.py --arch aarch64 --artifact "dist/linux/entropy-v$(sh scripts/public_version.sh)-aarch64.AppImage"', owner)
        self.assertIn('name: linux-release-startup-aarch64', owner)
        # Same pinned packager as x86_64, never a host toolchain or credentials.
        for forbidden in ('cargo build', 'rust-toolchain', 'Install Linux dependencies', 'secrets.MACOS', 'ERGOHAVEN_RELEASE_TOKEN'):
            self.assertNotIn(forbidden, owner)
        self.assertIn('cp dist/linux/*.pkg.tar.zst "dist/release/$prefix-aarch64.pkg.tar.zst"', owner)
        self.assertLess(owner.index('task docker:repro'), owner.index('Stage qualified Linux aarch64 release artifacts'))
        installer = job(text, 'packages-aarch64')
        self.assertIn('runs-on: ubuntu-24.04-arm', installer)
        self.assertIn('name: entropy-linux-packages-aarch64', installer)
        self.assertIn('name: Clean-install on Debian, Fedora and Arch Linux ARM', installer)
        self.assertIn('run: scripts/test_linux_install.sh', installer)

    def test_build_retains_platform_and_packaging_coverage(self):
        text = workflow('release-validation.yml')
        for marker in ('windows-latest', 'macos-15-intel', 'macos-15', 'ubuntu-latest',
                       'cargo test --all-targets', 'task docker:repro', 'scripts/test_linux_install.sh',
                       'test_macos_stable_signing.sh'):
            with self.subTest(marker=marker):
                self.assertIn(marker, text)

    def test_macos_executes_native_baseline_regressions(self):
        owner = job(workflow('release-validation.yml'), 'build')
        match = re.search(
            r'      - name: Test macOS baseline regressions\n(.*?)(?=      - name:|\Z)',
            owner, re.S)
        if match is None:
            self.fail('Missing macOS baseline regression step')
        step = match.group(1)
        self.assertIn("if: matrix.kind == 'macos'", step)
        required = (
            'application_layouts::tests::catalog_upgrade_adds_photoshop_and_only_fills_untouched_second_layers',
            'application_layouts::tests::catalog_revision_five_removes_only_untouched_retired_layouts',
            'application_layouts::tests::catalog_revision_three_adds_third_layer_only_to_stock_profiles',
            'application_layouts::tests::changed_preset_command_loses_its_old_icon_and_visuals_are_transmitted',
            'qmk_hid_host::fresh_dedicated_owner_never_receives_previous_profile_snapshot',
            'app::app_lifecycle::usb_hotplug_tests::tray_hidden_startup_discovers_and_connects_without_restoring_window',
            'i18n::tests::embedded_catalogs_have_unique_supported_keys_and_readable_values',
            'i18n::tests::indexed_catalog_keeps_sections_and_quoted_values',
            'i18n::tests::indexed_catalog_preserves_borrowed_escapes_and_decodes_owned_strings',
        )
        commands = [line.strip() for line in step.splitlines()
                    if line.strip().startswith('cargo test ')]
        self.assertEqual(commands, [
            f'cargo test --all-targets {name} -- --exact --test-threads=1'
            for name in required])

    def test_macos_runs_the_complete_native_suite_in_parallel(self):
        owner = job(workflow('release-validation.yml'), 'build')
        self.assertIn('uses: taiki-e/install-action@v2', owner)
        self.assertIn('tool: cargo-nextest@0.9.150', owner)
        match = re.search(
            r'      - name: Test full macOS suite in parallel\n(.*?)(?=      - name:|\Z)',
            owner, re.S)
        if match is None:
            self.fail('Missing full parallel macOS suite')
        self.assertEqual(textwrap.dedent(match.group(1)).strip(),
                         "if: matrix.kind == 'macos'\n"
                         'run: cargo nextest run --locked --all-targets --test-threads 4 --no-fail-fast')

    def test_build_proof_requires_complete_full_graph(self):
        owner = job(workflow('release-validation.yml'), 'complete')
        self.assertIn('needs: [plan, build, container, packages, container-aarch64, packages-aarch64]', owner)
        self.assertIn('always()', owner)
        self.assertIn('toJSON(needs)', owner)
        self.assertIn("needs.plan.outputs.run == 'true'", owner)
        self.assertIn('ci_policy.py record --profile build', owner)
        self.assertIn('ci-proof-build-${{ github.run_id }}-${{ github.run_attempt }}', owner)
        self.assertIn("('build', 'container', 'packages', 'container-aarch64', 'packages-aarch64')", owner)

    def test_nix_plan_and_both_systems_remain(self):
        text = workflow('nix.yml')
        owner = job(text, 'plan')
        self.assertIn("run: 'true'", owner)
        self.assertNotIn('ci_policy.py plan', owner)
        self.assertIn("needs.plan.outputs.run == 'true'", job(text, 'flake'))
        for marker in ('x86_64-linux', 'aarch64-linux', 'nix flake check', 'module-eval', 'entropy-ibus-engine'):
            self.assertIn(marker, text)

    def test_nix_completion_is_explicit_and_does_not_prove_skips(self):
        owner = job(workflow('nix.yml'), 'complete')
        self.assertIn('needs: [plan, flake]', owner)
        self.assertIn('always()', owner)
        self.assertIn('toJSON(needs)', owner)
        self.assertIn("needs.plan.outputs.run == 'true'", owner)
        self.assertIn('ci_policy.py record --profile nix', owner)
        self.assertIn('ci-proof-nix-${{ github.run_id }}-${{ github.run_attempt }}', owner)

    def test_only_same_event_and_ref_are_cancelled(self):
        for name in ('build.yml', 'release-validation.yml', 'nix.yml'):
            with self.subTest(workflow=name):
                text = workflow(name)
                self.assertIn('github.event_name', text)
                self.assertIn('github.ref', text)
                self.assertIn('cancel-in-progress: true', text)
    @staticmethod
    def completion_code(name):
        owner = job(workflow(name), 'complete')
        match = re.search(r"python3 - <<'PY'\n(.*?)^          PY$", owner, re.M | re.S)
        if match is None:
            raise AssertionError('Missing executable completion gate')
        return textwrap.dedent(match.group(1))

    @staticmethod
    def accepts(code, mode, plan, workers):
        needs = {'plan': {'result': plan}, **{name: {'result': result} for name, result in workers.items()}}
        with patch.dict(os.environ, {'NEEDS_JSON': json.dumps(needs), 'FULL_VALIDATION': mode}):
            try:
                exec(compile(code, '<actual-workflow-gate>', 'exec'), {})
            except SystemExit:
                return False
        return True

    def test_actual_completion_gates_reject_incomplete_or_failed_coverage(self):
        for filename, names in [('release-validation.yml', ('build', 'container', 'packages', 'container-aarch64', 'packages-aarch64')), ('nix.yml', ('flake',))]:
            code = self.completion_code(filename)
            good = dict.fromkeys(names, 'success')
            skipped = dict.fromkeys(names, 'skipped')
            with self.subTest(workflow=filename):
                self.assertTrue(self.accepts(code, 'true', 'success', good))
                self.assertTrue(self.accepts(code, 'false', 'success', skipped))
                self.assertFalse(self.accepts(code, '', 'success', skipped))
                self.assertFalse(self.accepts(code, 'true', 'failure', good))
                self.assertFalse(self.accepts(code, 'true', 'success', skipped))
                self.assertFalse(self.accepts(code, 'false', 'success', good))
                for name in names:
                    for state in ('failure', 'cancelled', 'skipped'):
                        bad = {**good, name: state}
                        self.assertFalse(self.accepts(code, 'true', 'success', bad))

    def test_gate_assertions_detect_isolated_removal_of_failures(self):
        for filename, names in [('release-validation.yml', ('build', 'container', 'packages', 'container-aarch64', 'packages-aarch64')), ('nix.yml', ('flake',))]:
            code = self.completion_code(filename)
            mutant = re.sub(r'(?m)^(\s*)raise SystemExit\(.*\)$', r'\1pass', code)
            self.assertNotEqual(code, mutant)
            bad = dict.fromkeys(names, 'failure')
            self.assertFalse(self.accepts(code, 'true', 'success', bad))
            # The same rejection assertion fails when only its real gate is removed.
            with self.assertRaises(AssertionError):
                self.assertFalse(self.accepts(mutant, 'true', 'success', bad))


if __name__ == '__main__':
    unittest.main()
