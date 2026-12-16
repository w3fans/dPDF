"""Published artifact identity and staging tests, runnable without native binaries."""
import hashlib
import json
import tempfile
import unittest
import zipfile
from pathlib import Path

from artifact_cache import digest
from validate_windows_artifact import CHECKS, check_provenance, extract_runtime, plan, portable_plan


class PublishedArtifact(unittest.TestCase):
    def test_diagnostics_cannot_start_compilation_or_desktop_actions(self):
        service = plan(Path('source'), 'dpdf.exe', 'pdfium.dll', 'qpdf.exe', 'service')
        self.assertEqual(tuple(t[0] for t in portable_plan(service, None)), CHECKS)
        self.assertEqual([t[0] for t in portable_plan(service, ['overlays', 'overlays'])], ['overlays'])
        for selection in ([], ['build'], ['user-registration'], ['overlays', 'unit-tests']):
            with self.assertRaises(ValueError):
                portable_plan(service, selection)
        with self.assertRaises(RuntimeError):
            portable_plan([t for t in service if t[0] != 'reader'], ['overlays'])

    def test_provenance_requires_release_target_and_exact_source(self):
        commit = 'a' * 40
        identity = dict(source_commit=commit, target='x86_64-pc-windows-msvc', profile='release')
        def verify(record, checksum=None):
            data = json.dumps(dict(identity=record)).encode()
            return check_provenance(data, checksum or hashlib.sha256(data).hexdigest(), commit)
        self.assertEqual(verify(identity)['identity'], identity)
        with self.assertRaises(ValueError):
            verify(identity, '0' * 64)
        for field in identity:
            with self.subTest(field=field), self.assertRaises(ValueError):
                verify(identity | {field: 'wrong'})

    def test_extracts_only_runtime_and_rejects_unverified_zip(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / 'published.zip'
            staging = root / 'staging'
            staging.mkdir()
            with zipfile.ZipFile(archive, 'w') as package:
                for name in ('dpdf.exe', 'pdfium.dll', 'qpdf.exe', 'qpdf30.dll'):
                    package.writestr(name, name)
                package.writestr('docs/NOTICE', 'not staged')
                package.writestr('../outside.dll', 'not staged')
            with self.assertRaisesRegex(ValueError, 'ZIP SHA-256 mismatch'):
                extract_runtime(archive, '0' * 64, staging)
            self.assertEqual(list(staging.iterdir()), [])
            hashes = extract_runtime(archive, digest(archive), staging)
            self.assertEqual(set(hashes), {'dpdf.exe', 'pdfium.dll', 'qpdf.exe', 'qpdf30.dll'})
            self.assertEqual(hashes['dpdf.exe'], digest(staging / 'dpdf.exe'))
            self.assertFalse((root / 'outside.dll').exists())

    def test_rejects_case_insensitive_duplicate_runtime_member(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / 'published.zip'
            with zipfile.ZipFile(archive, 'w') as package:
                package.writestr('dpdf.exe', b'first')
                package.writestr('DPDF.EXE', b'second')
            with self.assertRaisesRegex(ValueError, 'Duplicate runtime member'):
                extract_runtime(archive, digest(archive), root)


if __name__ == '__main__':
    unittest.main()
