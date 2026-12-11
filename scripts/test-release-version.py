#!/usr/bin/env python3
"""Public adapter unit checks; opt-in installed-controller integration uses temporary files."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

INTEGRATION_POLICY = None

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location('release_version', ROOT / 'scripts/release-version.py')
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


class ReleaseVersionTests(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory(prefix='dpdf-release-test-')
        self.addCleanup(self.folder.cleanup)
        self.root = Path(self.folder.name)
        self.addCleanup(setattr, release, 'ROOT', release.ROOT)
        release.ROOT = self.root
        if INTEGRATION_POLICY is None:
            self.preflight = self.enterContext(patch.object(release.subprocess, 'check_output', return_value='v0.1.1\n'))
            self.validate = self.enterContext(patch.object(release.subprocess, 'run'))
        else:
            policy = self.root / (
                '.agents/release-policy.yaml'
                if INTEGRATION_POLICY.suffix in ('.yaml', '.yml')
                else 'ops/release-policy.json'
            )
            policy.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(INTEGRATION_POLICY, policy)
            fallback_path = Path('.agents/bin/release-controller')
            installed_fallback = ROOT / fallback_path
            if installed_fallback.is_file():
                fixture_fallback = self.root / fallback_path
                fixture_fallback.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(installed_fallback, fixture_fallback)
        for relative in ('release.sh',):
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / relative, target)
        (self.root / 'Cargo.toml').write_text('[package]\nname = "dpdf"\nversion = "0.1.0"\n')
        (self.root / 'Cargo.lock').write_text('version = 4\n\n[[package]]\nname = "dpdf"\nversion = "0.1.0"\n')
        (self.root / 'README.md').write_text('**Current version: 0.1.0 — development preview.**\n', encoding='utf-8')
        (self.root / 'CHANGELOG.md').write_text('# Changelog\n\n## Unreleased\n\n- Fix a Windows export failure.\n\n## 2026-10-28\n\n- Original history.\n')

    def test_standard_patch_synchronizes_files_and_is_resumable(self):
        prepared = release.prepare()
        if INTEGRATION_POLICY is None:
            policy = str(self.root / 'ops/release-policy.json')
            self.preflight.assert_called_once_with(
                [str(self.root / 'release.sh'), 'preflight', 'patch', '0.1.0', policy, str(self.root)], text=True)
            self.validate.assert_called_once_with(
                [str(self.root / 'release.sh'), 'validate-result', 'patch', '0.1.0', 'v0.1.1', policy], check=True)
        self.assertEqual(prepared['tag'], 'v0.1.1')
        self.assertEqual(release.prepare(), prepared)
        if INTEGRATION_POLICY is None:
            self.assertEqual(self.preflight.call_count, 1)
            self.assertEqual(self.validate.call_count, 1)
        self.assertEqual(release.verify('v0.1.1'), prepared)
        changelog = (self.root / 'CHANGELOG.md').read_text()
        self.assertEqual(changelog.count('- Fix a Windows export failure.'), 1)
        self.assertIn('## Unreleased\n\n## 0.1.1 - ', changelog)
        self.assertIn('## 2026-10-28', changelog)
        self.assertTrue((self.root / prepared['notes']).is_file())

    def test_notes_describe_conditional_packages_and_combined_license(self):
        prepared = release.prepare()
        notes = (self.root / prepared['notes']).read_text()
        self.assertIn('Fedora 44/45 RPMs are published only after', notes)
        self.assertIn('Check the package source commit and validation record', notes)
        self.assertIn('dPDF-owned source: Apache-2.0', notes)
        self.assertIn('combined application uses Slint under GPL-3.0-only', notes)
        self.assertNotIn('no qualified installer is attached', notes)
        self.assertIn('MadeWithSlint-logo-whitebg.png', notes)
        self.assertIn('/coprs/zvegelj/dpdf/', notes)

    def test_release_notes_use_configured_copr_project(self):
        routing = self.root / 'ops/build-routing.json'
        routing.parent.mkdir(exist_ok=True)
        routing.write_text(json.dumps({'copr_project': 'zvegelj/apps'}))
        prepared = release.prepare()
        notes = (self.root / prepared['notes']).read_text()
        self.assertIn('/coprs/zvegelj/apps/', notes)
        self.assertNotIn('/coprs/zvegelj/dpdf/', notes)

    def test_unrecognized_copr_project_prevents_release_preparation(self):
        routing = self.root / 'ops/build-routing.json'
        routing.parent.mkdir(exist_ok=True)
        routing.write_text(json.dumps({'copr_project': 'example/unapproved'}))
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, 'Unexpected dPDF COPR project'):
            release.prepare()
        self.assertEqual(self.snapshot(), before)

    def test_authority_uses_installed_project_policy(self):
        if INTEGRATION_POLICY is not None:
            self.skipTest('Policy routing is checked by the public unit suite')
        policy = self.root / '.agents/release-policy.yaml'
        policy.parent.mkdir()
        policy.write_text('schema_version: 1\n')
        release.prepare()
        self.preflight.assert_called_once_with(
            [str(self.root / 'release.sh'), 'preflight', 'patch', '0.1.0',
             str(policy), str(self.root)], text=True)
        self.validate.assert_called_once_with(
            [str(self.root / 'release.sh'), 'validate-result', 'patch', '0.1.0',
             'v0.1.1', str(policy)], check=True)

    def test_mismatched_versions_and_tags_fail_closed(self):
        release.prepare()
        with self.assertRaises(ValueError):
            release.verify('v0.2.0')
        (self.root / 'Cargo.lock').write_text('version = 4\n\n[[package]]\nname = "dpdf"\nversion = "0.1.0"\n')
        with self.assertRaises(ValueError):
            release.verify()
        manifest = json.loads((self.root / 'release.json').read_text())
        self.assertEqual(manifest['tag'], 'v0.1.1')

    def test_stable_intent_uses_standard_and_retains_channel_on_resume(self):
        if INTEGRATION_POLICY is None:
            self.preflight.return_value = 'v0.2.0\n'
        view = release.prepare('stable')
        self.assertEqual(view['tag'], 'v0.2.0')
        self.assertEqual(view['channel'], 'stable')
        self.assertEqual(release.prepare('stable'), view)
        with self.assertRaisesRegex(ValueError, 'requested intent'):
            release.prepare('patch')
        notes = (self.root / view['notes']).read_text()
        self.assertTrue(notes.startswith('# dPDF v0.2.0 — stable'))
        self.assertNotIn('remains reserved', notes)
        self.assertIn('Current version: 0.2.0 — stable.', (self.root / 'README.md').read_text())
        self.assertIn('## 0.2.0 - ', (self.root / 'CHANGELOG.md').read_text())
        manifest = self.root / 'release.json'
        manifest.write_text(json.dumps(dict(view, channel='development-preview')))
        with self.assertRaisesRegex(ValueError, 'channel mismatch'):
            release.verify('v0.2.0')

    def snapshot(self):
        return {str(path.relative_to(self.root)): path.read_bytes()
                for path in self.root.rglob('*') if path.is_file()}

    def test_beta_uses_numbered_controller_result_and_resumes(self):
        if INTEGRATION_POLICY is None:
            self.preflight.return_value = 'v0.3.0-beta.1\n'
        prepared = release.prepare('beta')
        self.assertEqual(prepared['channel'], 'beta')
        self.assertEqual(release.verify('v0.3.0-beta.1'), prepared)
        self.assertEqual(release.prepare('beta'), prepared)
        if INTEGRATION_POLICY is None:
            self.preflight.assert_called_once_with(
                [str(self.root / 'release.sh'), 'preflight', 'beta', '0.1.0',
                 str(self.root / 'ops/release-policy.json'), str(self.root)], text=True)
        self.assertIn('Current version: 0.3.0-beta.1 — beta.', (self.root / 'README.md').read_text())
        self.assertTrue((self.root / prepared['notes']).read_text().startswith('# dPDF v0.3.0-beta.1 — beta'))
        with self.assertRaisesRegex(ValueError, 'requested intent'):
            release.prepare('stable')

    def test_failed_controller_preserves_files(self):
        if INTEGRATION_POLICY is not None:
            self.skipTest('Injected process failure belongs to the public unit suite')
        for boundary in (self.preflight, self.validate):
            with self.subTest(boundary=boundary):
                before = self.snapshot()
                boundary.side_effect = subprocess.CalledProcessError(2, 'controller')
                with self.assertRaises(subprocess.CalledProcessError):
                    release.prepare()
                self.assertEqual(self.snapshot(), before)
                boundary.side_effect = None

    def test_forbidden_targets_preserve_files(self):
        if INTEGRATION_POLICY is not None:
            self.skipTest('Injected controller results belong to the public unit suite')
        for intent, target in (('patch', 'v0.2.0'), ('patch', 'v0.1.100'),
                               ('patch', 'garbage'), ('beta', 'v0.3.0')):
            with self.subTest(intent=intent, target=target):
                before = self.snapshot()
                self.preflight.return_value = target
                with self.assertRaises(ValueError):
                    release.prepare(intent)
                self.assertEqual(self.snapshot(), before)

    def test_pending_version_mismatch_preserves_files(self):
        release.prepare()
        pending = self.root / '.agents/runtime/preview-pending.json'
        pending.write_text(json.dumps({'version': '0.1.9'}))
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, 'Pending release'):
            release.prepare()
        self.assertEqual(self.snapshot(), before)

    def set_version(self, value):
        for relative in ('Cargo.toml', 'Cargo.lock', 'README.md'):
            target = self.root / relative
            target.write_text(target.read_text().replace('0.1.0', value))

    def test_patch_after_99_never_releases(self):
        self.set_version('0.1.99')
        if INTEGRATION_POLICY is None:
            self.preflight.return_value = 'v0.2.0\n'
        with self.assertRaisesRegex(ValueError, 'milestone boundary'):
            release.prepare()
        self.assertIn('version = "0.1.99"', (self.root / 'Cargo.toml').read_text())

    def test_three_digit_patch_numbers_fail_closed(self):
        self.set_version('0.1.100')
        (self.root / 'release.json').write_text(json.dumps({'version': '0.1.100', 'tag': 'v0.1.100'}))
        with self.assertRaisesRegex(ValueError, 'Three-digit'):
            release.verify()

    def test_license_and_public_attribution_are_required_for_apache_preview(self):
        with (self.root / 'Cargo.toml').open('a') as stream:
            stream.write('license = "Apache-2.0"\n')
        with self.assertRaisesRegex(ValueError, 'Missing product license/notice'):
            release.prepare()
        for relative in ['LICENSE', 'NOTICE', 'packaging/licenses/slint/LicenseRef-Slint-Royalty-free-2.0.md',
                         'packaging/licenses/slint/GPL-3.0-only.txt']:
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / relative, target)
        with self.assertRaisesRegex(ValueError, 'Missing public Slint attribution'):
            release.verify()
        with (self.root / 'README.md').open('a') as stream:
            stream.write('MadeWithSlint-logo-whitebg.png\n')
        self.assertEqual(release.verify()['tag'], 'v0.1.1')


@unittest.skipUnless(shutil.which('bash') and shutil.which('flock'), 'Fedora release adapter tools required')
class ReleaseReportTests(unittest.TestCase):
    def test_stable_reports_preserve_tracked_validation(self):
        names = {
            'reader-benchmark-latest.json', 'shared-reader-memory-latest.json',
            'rust-block-latest.json', 'poppler-latest.json',
            'combined-block-prototype-latest.json', 'block-geometry-latest.json',
        }
        cases = (
            ('stable', 'stable', 'target/release-qualification'),
            ('patch', 'development-preview', 'docs/validation'),
        )
        for intent, channel, destination in cases:
            with self.subTest(intent=intent), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                for name in ('bin', 'scripts', 'authority', 'docs/validation'):
                    (root / name).mkdir(parents=True)
                shutil.copy2(ROOT / 'release.sh', root)
                for name in names:
                    (root / 'docs/validation' / name).write_text('tracked\n')

                # Exercise the actual shell adapter with local stand-ins for builds,
                # report generation and the separate registered publisher.
                scripts = {
                    'bin/git': 'exit 0', 'bin/cargo': 'exit 0', 'build': 'exit 0',
                    'scripts/sync-release.sh': 'touch synchronized',
                    'authority/release.sh': 'test "$1" = publish-release && touch published',
                    'bin/python3': """set -eu
case "$*" in
    'scripts/release-version.py verify --channel') printf '%s\\n' "$FIXTURE_CHANNEL" ;;
    'scripts/release-version.py prepare --intent '*) touch .agents/runtime/preview-pending.json ;;
esac
while [ "$#" -gt 0 ]; do
    if [ "$1" = --output ]; then
        printf 'generated\\n' > "$2"
        break
    fi
    shift
done
""",
                }
                for name, script in scripts.items():
                    path = root / name
                    path.write_text(f'#!/bin/sh\n{script}\n')
                    path.chmod(0o755)
                env = dict(PATH=f'{root / "bin"}{os.pathsep}{os.environ["PATH"]}',
                           FIXTURE_CHANNEL=channel, DPDF_RELEASE_CHECKOUT=str(root / 'authority'),
                           DPDF_PDFIUM_LIBRARY='engine', DPDF_QPDF_BINARY='qpdf',
                           DPDF_TEST_READER_BENCHMARK='1', DPDF_READER_BASELINE_BINARY='reference',
                           DPDF_TEST_POPPLER='1', DPDF_TEST_BLOCK_PROTOTYPE='1', DPDF_TEST_BLOCK_GEOMETRY='1')
                subprocess.run(['bash', 'release.sh', intent], cwd=root, env=env, check=True, timeout=10)
                self.assertTrue((root / 'published').is_file())
                for name in sorted(names):
                    report = root / destination / name
                    self.assertTrue(report.is_file(), f'Report was not generated at {destination}/{name}')
                    self.assertEqual(report.read_text(), 'generated\n')
                    expected = 'tracked\n' if channel == 'stable' else 'generated\n'
                    self.assertEqual((root / 'docs/validation' / name).read_text(), expected)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--integration-policy', type=Path, help='Opt in to real installed-controller tests with an authority policy')
    args, remaining = parser.parse_known_args()
    if args.integration_policy:
        INTEGRATION_POLICY = args.integration_policy.resolve()
        if not INTEGRATION_POLICY.is_file():
            parser.error('Integration unavailable: authority policy file is missing')
        print('INTEGRATION: release adapter selects the installed controller in temporary project fixtures', flush=True)
    unittest.main(argv=[sys.argv[0], *remaining])
