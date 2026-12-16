"""Provenance and mutation regressions for native artifact reuse."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import artifact_cache as cache
import build_windows
import stage_installer
import copy


class Artifacts(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.env = {'CARGO_HOME': str(self.root / 'cargo')}
        self.identity = cache.identity('a' * 40, 'compiler', 'cargo', self.env)
        self.original = self.root / 'compiled.exe'
        self.original.write_bytes(b'controlled artifact fixture')

    def hosted_fixture(self):
        source = self.root / 'source'
        source.mkdir()
        (source / 'build.ps1').write_text('# synthetic adapter')
        identity = cache.identity('a' * 40, 'compiler', 'cargo', self.env,
                                  cache.digest(source / 'build.ps1'))
        target = self.root / 'target'
        binary = target / 'release/dpdf.exe'
        binary.parent.mkdir(parents=True)
        binary.write_bytes(self.original.read_bytes())
        names = {'ci-contract', 'powershell-syntax'} | {
            name for name, _, _ in build_windows.validate_windows.plan(
                source, 'binary', 'pdfium', 'qpdf', 'service')}
        report = dict(status='PASS', lane='hosted', source_commit='a' * 40,
                      compiler='compiler', toolchain='cargo', artifact_identity=identity,
                      binary_sha256=cache.digest(binary),
                      checks=[dict(name=name, status='PASS') for name in sorted(names)])
        return source, target, binary, report

    def test_tag_artifact_survives_target_rebuild_and_requires_matching_validation(self):
        source, target, binary, report = self.hosted_fixture()
        report.update(source_ref='v0.2.0', run_url='https://example.test/runs/7', run_attempt='2')
        snapshot = cache.store(self.root, report['artifact_identity'], binary)
        binary.write_bytes(b'a later build at the same target path')
        receipt = self.root / 'report.json'
        transfer = self.root / 'transfer'
        def stage(**changes):
            receipt.write_text(json.dumps(report | changes))
            stage_installer.stage(self.root, receipt, transfer, 'a' * 40, 'v0.2.0',
                                  'https://example.test/runs/7', '2')
        for field, value in [('lane', 'desktop'), ('status', 'FAIL'), ('status', 'CANCELLED'),
                             ('source_ref', 'main'), ('source_commit', 'b' * 40),
                             ('run_url', 'another-run'), ('run_attempt', '1'),
                             ('binary_sha256', '0' * 64)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                stage(**{field: value})
            self.assertFalse(transfer.exists())
        stage()
        transferred = json.loads((transfer / 'report.json').read_text())
        self.assertEqual(report, transferred)
        packaged, record = build_windows.reuse_hosted(
            source, 'a' * 40, transferred, transfer, self.root / 'installer')
        self.assertEqual(packaged.read_bytes(), self.original.read_bytes())
        self.assertEqual(record['hosted_validation_run'], report['run_url'])
        snapshot.unlink()
        with self.assertRaisesRegex(ValueError, 'artifact path'):
            stage()

    def test_installer_is_downstream_of_hosted_tag_validation_only(self):
        workflows = Path(__file__).resolve().parents[2] / '.github/workflows'
        validation = (workflows / 'windows-validation.yml').read_text()
        installer = (workflows / 'windows-installer.yml').read_text()
        lane = (workflows / 'windows-lane.yml').read_text()
        self.assertIn('  installer:\n    needs: hosted', validation)
        self.assertIn('uses: ./.github/workflows/windows-installer.yml', validation)
        self.assertIn('validated_artifact: ${{ needs.hosted.outputs.installer_input }}', validation)
        self.assertIn('value: ${{ jobs.validate.outputs.installer_input }}', lane)
        self.assertIn('stage_installer.py', lane)
        self.assertNotIn('    tags:', installer)
        self.assertIn('name: ${{ inputs.validated_artifact }}', installer)
        self.assertIn('--reuse-report "$inputDir/report.json" --reuse-target "$inputDir"', installer)
        build_if = installer.split('- name: Build optimized executable')[1].splitlines()[1]
        self.assertIn("github.ref == 'refs/heads/ci/windows-installer'", build_if)
        self.assertIn("github.event_name == 'workflow_dispatch'", build_if)

    def test_hosted_recovery_requires_exact_passed_source_and_bytes(self):
        source, target, binary, report = self.hosted_fixture()
        snapshot, record = build_windows.reuse_hosted(source, 'a' * 40, report, target, self.root / 'cache')
        self.assertEqual(snapshot.read_bytes(), binary.read_bytes())
        self.assertTrue(record['artifact_reused'])
        self.assertNotIn('native_acceptance', record)
        for key, value in [('status', 'FAIL'), ('source_commit', 'b' * 40), ('lane', 'desktop')]:
            changed = copy.deepcopy(report)
            changed[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                build_windows.reuse_hosted(source, 'a' * 40, changed, target, self.root / 'cache')
        binary.write_bytes(b'tampered cache')
        with self.assertRaisesRegex(ValueError, 'no rebuild'):
            build_windows.reuse_hosted(source, 'a' * 40, report, target, self.root / 'cache')

    def test_hosted_recovery_rejects_missing_checks_or_changed_adapter(self):
        source, target, binary, report = self.hosted_fixture()
        changed = copy.deepcopy(report)
        changed['checks'].pop()
        with self.assertRaises(ValueError):
            build_windows.reuse_hosted(source, 'a' * 40, changed, target, self.root / 'cache')
        (source / 'build.ps1').write_text('# changed adapter')
        with self.assertRaisesRegex(ValueError, 'provenance'):
            build_windows.reuse_hosted(source, 'a' * 40, report, target, self.root / 'cache')

    def test_immutable_snapshot_survives_later_target_builds(self):
        snapshot = cache.store(self.root, self.identity, self.original)
        self.original.write_bytes(b'next commit output')
        self.assertEqual(cache.load(self.root, self.identity), snapshot)
        self.assertEqual(snapshot.read_bytes(), b'controlled artifact fixture')
        receipt = json.loads((cache.folder(self.root, self.identity) / 'artifact.json').read_text())
        self.assertEqual(receipt['scope'], 'build_identity_only')

    def test_interrupted_copy_leaves_no_artifact_and_allows_retry(self):
        def partial_copy(source, destination):
            destination.write_bytes(b'partial')
            raise OSError('fixture copy interrupted')

        with patch.object(cache.shutil, 'copyfile', side_effect=partial_copy):
            with self.assertRaisesRegex(OSError, 'fixture copy interrupted'):
                cache.store(self.root, self.identity, self.original)
        artifact_dir = cache.folder(self.root, self.identity)
        self.assertEqual([path for path in artifact_dir.rglob('*') if path.is_file()], [])
        self.assertIsNone(cache.load(self.root, self.identity))
        snapshot = cache.store(self.root, self.identity, self.original)
        self.assertEqual(cache.load(self.root, self.identity), snapshot)

    def test_commit_compiler_cargo_and_flags_do_not_cross_reuse(self):
        cache.store(self.root, self.identity, self.original)
        alternatives = [cache.identity('b' * 40, 'compiler', 'cargo', self.env),
                        cache.identity('a' * 40, 'changed compiler', 'cargo', self.env),
                        cache.identity('a' * 40, 'compiler', 'changed cargo', self.env),
                        cache.identity('a' * 40, 'compiler', 'cargo', self.env | {'RUSTFLAGS': '-C opt-level=1'}),
                        cache.identity('a' * 40, 'compiler', 'cargo', self.env | {'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS': '-C debuginfo=2'})]
        for expected in alternatives:
            with self.subTest(expected=expected):
                self.assertIsNone(cache.load(self.root, expected))

    def test_global_cargo_config_change_invalidates_identity(self):
        home = Path(self.env['CARGO_HOME'])
        home.mkdir()
        cache.store(self.root, self.identity, self.original)
        (home / 'config.toml').write_text('[build]\nrustflags = ["-C", "debuginfo=2"]\n')
        changed = cache.identity('a' * 40, 'compiler', 'cargo', self.env)
        self.assertNotEqual(changed, self.identity)
        self.assertIsNone(cache.load(self.root, changed))

    def test_changed_bytes_and_tampered_receipt_fail_closed(self):
        snapshot = cache.store(self.root, self.identity, self.original)
        snapshot.write_bytes(b'tampered')
        with self.assertRaisesRegex(ValueError, 'hash mismatch'):
            cache.load(self.root, self.identity)
        receipt = cache.folder(self.root, self.identity) / 'artifact.json'
        record = json.loads(receipt.read_text())
        record['binary_sha256'] = '../outside'
        receipt.write_text(json.dumps(record))
        with self.assertRaisesRegex(ValueError, 'identity mismatch'):
            cache.load(self.root, self.identity)

    def test_symlink_snapshot_is_refused(self):
        snapshot = cache.store(self.root, self.identity, self.original)
        snapshot.unlink()
        try:
            snapshot.symlink_to(self.original)
        except OSError:
            self.skipTest('Symlink privilege unavailable')
        with self.assertRaisesRegex(ValueError, 'artifact path'):
            cache.load(self.root, self.identity)

    def test_cargo_manifest_selects_real_output_in_both_encodings(self):
        target = self.root / 'target'
        binary = target / 'x86_64-pc-windows-msvc/release/dpdf.exe'
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b'actual output fixture')
        event = dict(reason='compiler-artifact', target=dict(name='dpdf', kind=['bin']),
                     profile=dict(test=False), executable=str(binary))
        for encoding in ('utf-8', 'utf-16'):
            manifest = self.root / ('manifest-' + encoding)
            manifest.write_text(json.dumps(event) + '\n', encoding=encoding)
            self.assertEqual(cache.built_binary(manifest, target), binary.resolve())

    def test_cargo_manifest_rejects_unrelated_and_ambiguous_outputs(self):
        target = self.root / 'target'
        target.mkdir()
        event = dict(reason='compiler-artifact', target=dict(name='dpdf', kind=['bin']),
                     profile=dict(test=False), executable=str(self.original))
        manifest = self.root / 'manifest'
        manifest.write_text(json.dumps(event) + '\n')
        with self.assertRaisesRegex(ValueError, 'expected native'):
            cache.built_binary(manifest, target)
        event['profile']['test'] = True
        manifest.write_text(json.dumps(event) + '\n')
        with self.assertRaisesRegex(ValueError, 'exactly one'):
            cache.built_binary(manifest, target)

    def test_native_acceptance_cannot_be_inferred_from_cache_or_partial_results(self):
        report = dict(status='PASS', lane='self-hosted', source_commit='a' * 40,
                      binary_sha256='b' * 64, checks=[dict(name='build', status='PASS')])
        cache.validate_acceptance(report, 'a' * 40, 'b' * 64, {'build'})
        for field, value in [('status', 'QUEUED'), ('lane', 'hosted'),
                             ('source_commit', 'c' * 40), ('binary_sha256', 'd' * 64)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                cache.validate_acceptance(report | {field: value}, 'a' * 40, 'b' * 64, {'build'})
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            cache.validate_acceptance(report, 'a' * 40, 'b' * 64, {'build', 'reader'})
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            cache.validate_acceptance(report | {'checks': [dict(name='build', status='SKIP')]},
                                      'a' * 40, 'b' * 64, {'build'})


if __name__ == '__main__':
    unittest.main()
