#!/usr/bin/env python3
"""Headless reader acceptance against original fixtures; requires a built executable and PDFium."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from importlib.util import module_from_spec, spec_from_file_location

spec = spec_from_file_location("sample", Path(__file__).with_name("make-sample.py"))
sample = module_from_spec(spec)
spec.loader.exec_module(sample)


def rotate(rect, degrees):
    x, y, width, height = rect
    if degrees == 90:
        return [1 - y - height, x, height, width]
    if degrees == 180:
        return [1 - x - width, 1 - y - height, width, height]
    if degrees == 270:
        return [y, 1 - x - width, height, width]
    return rect


def bookmark_fixture():
    return sample.write_pdf([
        b"<< /Type /Catalog /Pages 2 0 R /Outlines 3 0 R >>",
        b"<< /Type /Pages /Count 2 /Kids [4 0 R 5 0 R] >>",
        b"<< /Type /Outlines /First 6 0 R /Last 9 0 R /Count 4 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> >>",
        b"<< /Title (First page) /Parent 3 0 R /Next 7 0 R /Dest [4 0 R /Fit] >>",
        b"<< /Title (Before document) /Parent 3 0 R /Prev 6 0 R /Next 8 0 R /Dest [-2 /Fit] >>",
        b"<< /Title (Past document) /Parent 3 0 R /Prev 7 0 R /Next 9 0 R /Dest [99 /Fit] >>",
        b"<< /Title (Second page) /Parent 3 0 R /Prev 8 0 R /Dest [5 0 R /Fit] >>",
    ])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/dpdf"))
    parser.add_argument("--pdfium", type=Path)
    args = parser.parse_args()
    binary = str(args.binary.resolve())
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    if args.pdfium:
        env["DPDF_PDFIUM_LIBRARY"] = str(args.pdfium.resolve())

    def search(path, query):
        result = subprocess.run([binary, "--probe-search", str(path), query], env=env,
                                text=True, capture_output=True, check=True, timeout=30)
        return json.loads(result.stdout)

    def select(path, points):
        result = subprocess.run([binary, '--probe-select', str(path), '1', *map(str, points)], env=env,
                                text=True, capture_output=True, check=True, timeout=30)
        return json.loads(result.stdout)['text']

    with tempfile.TemporaryDirectory(prefix="dpdf-reader-acceptance-") as folder:
        folder = Path(folder)
        plain = folder / "50-pages.pdf"
        plain.write_bytes(sample.make_pdf(50))
        for query in ("payment", "PAYMENT"):
            result = search(plain, query)
            assert result["matches"] == 100 and result["rectangles"] == 100, result
            assert not result["truncated"], result
        for query in ("", "a phrase absent from the sample"):
            assert search(plain, query)["matches"] == 0
        print("PASS: occurrence counts, case-insensitive, empty and absent queries")

        for cropped in (False, True):
            reference = None
            for degrees in (0, 90, 180, 270):
                path = folder / f"crop-{cropped}-rotation-{degrees}.pdf"
                path.write_bytes(sample.make_pdf(3, degrees, cropped))
                # Use a unique phrase per page: intrinsic rotation can change the
                # extraction order of repeated words, so 'first payment' is ambiguous.
                result = search(path, "payment due")
                assert result["matches"] == 3 and result["rectangles"] == 3, result
                rect = result["first"]
                assert len(rect) == 4 and rect[2] > 0 and rect[3] > 0, result
                assert all(-0.001 <= value <= 1.001 for value in rect), result
                if degrees == 0:
                    reference = rect
                expected = rotate(reference, degrees)
                assert all(abs(a - b) < 0.001 for a, b in zip(rect, expected)), (cropped, degrees, rect, expected)
                # Drag along the middle of the phrase, then back, in its own direction.
                x, y, width, height = reference
                ends = [rotate([x + offset, y + height / 2, 0, 0], degrees)[:2] for offset in (0, width)]
                selected = select(path, ends[0] + ends[1])
                assert select(path, ends[1] + ends[0]) == selected, (cropped, degrees)
                assert selected.strip() == 'payment due', (cropped, degrees, selected)
                corners = [rotate([value, value, 0, 0], degrees)[:2] for value in (0, 1)]
                whole = select(path, corners[0] + corners[1])
                assert 'Search for payment' in whole and 'Authorized signature:' in whole, whole
                # Points in one empty area snap to the same place in the text.
                assert not select(path, rotate([0.01, 0.5, 0, 0], degrees)[:2] + rotate([0.02, 0.5, 0, 0], degrees)[:2])
            print(f"PASS: highlight geometry at 0/90/180/270 degrees, cropped={cropped}")
        print('PASS: text selection in both drag directions at all intrinsic rotations/crop offsets')
        for rect in ([0, 0, 1.5, 0.1], [0, 0, float('nan'), 0.1], [-0.5, 0.9, 0.5, 0.5]):
            result = subprocess.run([binary, '--probe-select', str(plain), '1', *map(str, rect)], env=env,
                                    text=True, capture_output=True, timeout=30)
            assert result.returncode != 0, rect
        print('PASS: malformed and out-of-page selection points rejected')

        outline = folder / "broken-bookmarks.pdf"
        outline.write_bytes(bookmark_fixture())
        result = subprocess.run([binary, "--benchmark-reader", str(outline)], env=env,
                                capture_output=True, check=True, timeout=30)
        metadata = json.loads(result.stdout)
        assert metadata["pages"] == metadata["bookmarks"] == 2, metadata
        print("PASS: reader keeps valid bookmarks and skips destinations outside the document")

        # The edit/mark/review invalidation warnings depend on this count.
        def signature_fixture(fields):
            objects = [f"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{' '.join(f'{5 + 2 * i} 0 R' for i in range(fields))}] /SigFlags 3 >> >>".encode(),
                       b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
                       f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents 4 0 R /Annots [{' '.join(f'{5 + 2 * i} 0 R' for i in range(fields))}] >>".encode(),
                       b"<< /Length 0 >>\nstream\n\nendstream"]
            for index in range(fields):
                objects.append(f"<< /Type /Annot /Subtype /Widget /FT /Sig /T (Signature{index + 1}) /Rect [0 0 0 0] /F 132 /P 3 0 R /V {6 + 2 * index} 0 R >>".encode())
                objects.append(b"<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 0 0 0] /Contents <" + b"00" * 64 + b"> >>")
            return sample.write_pdf(objects)

        for fields in (0, 1, 2):
            signed = folder / f"signed-{fields}.pdf"
            signed.write_bytes(signature_fixture(fields))
            result = subprocess.run([binary, "--benchmark-reader", str(signed)], env=env,
                                    capture_output=True, check=True, timeout=30)
            assert json.loads(result.stdout)["signatures"] == fields, (fields, result.stdout)
        print("PASS: reader counts existing digital signatures that trigger the invalidation warning")

        many = folder / "many-matches.pdf"
        # Ten visible markers per page put the final occurrence exactly at the cap.
        many.write_bytes(sample.make_pdf(1000, title=" ".join(["Q"] * 10)))
        exact = search(many, "Q")
        assert exact["matches"] == 10000 and not exact["truncated"], exact
        limited = search(many, "e")
        assert limited["matches"] == 10000 and limited["truncated"], limited
        print("PASS: 10,000 occurrences are complete; excess occurrences report truncation")

        invalid = folder / "invalid.pdf"
        invalid.write_bytes(b"not a PDF")
        for path in (invalid, folder / "missing.pdf"):
            result = subprocess.run([binary, "--probe", str(path)], env=env,
                                    text=True, capture_output=True, timeout=30)
            assert result.returncode != 0, path
        print("PASS: malformed and missing PDFs fail without a successful result")

        nonregular = [folder / "directory.pdf"]
        nonregular[0].mkdir()
        if hasattr(os, "mkfifo"):
            pipe = folder / "pipe.pdf"
            os.mkfifo(pipe)
            nonregular.append(pipe)
            alias = folder / "linked.pdf"
            alias.symlink_to(plain)
            subprocess.run([binary, "--benchmark-reader", str(alias)], env=env,
                           capture_output=True, check=True, timeout=30)
        for path in nonregular:
            result = subprocess.run([binary, "--benchmark-reader", str(path)], env=env,
                                    capture_output=True, timeout=5)
            assert result.returncode != 0 and b"PDF input must be a regular file" in result.stderr, result
        print("PASS: reader snapshots reject non-regular inputs without waiting for a pipe writer")


if __name__ == "__main__":
    main()
