"""Published artifact identity and staging tests, runnable without native binaries."""
import tempfile
import unittest
import zipfile
from pathlib import Path

from artifact_cache import digest
from validate_windows_artifact import extract_runtime


class PublishedArtifact(unittest.TestCase):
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
