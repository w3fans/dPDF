#!/usr/bin/env python3
"""Independent Poppler and Ghostscript checks for page operations, replacement, visual marks and review exports."""
import argparse
import copy
import hashlib
import importlib.util
import json
import os
import xml.etree.ElementTree as ET
from pathlib import Path
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('target/release/dpdf'))
    parser.add_argument('--pdfium', type=Path, required=True)
    parser.add_argument('--qpdf', type=Path, required=True)
    parser.add_argument('--pdftoppm', default='pdftoppm')
    parser.add_argument('--pdftotext', default='pdftotext')
    parser.add_argument('--pdftohtml', default='pdftohtml')
    parser.add_argument('--gs', default='gs')
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location('fixture', Path(__file__).with_name('check-pages.py'))
    fixture = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(fixture)
    binary = str(args.binary.resolve())
    env = dict(os.environ, DPDF_PDFIUM_LIBRARY=str(args.pdfium.resolve()),
               DPDF_QPDF_BINARY=str(args.qpdf.resolve()))

    def run(command):
        result = subprocess.run(list(map(str, command)), env=env, capture_output=True, timeout=90)
        if result.returncode:
            raise RuntimeError(result.stderr.decode('utf-8', errors='replace'))
        return result.stdout

    def text(path):
        return run([args.pdftotext, '-layout', '-enc', 'UTF-8', path, '-'])

    def raster(path, page=1, hide=False):
        options = ['-hide-annotations'] if hide else []
        data = run([args.pdftoppm, '-cropbox', '-singlefile', '-r', '96',
                    '-f', page, '-l', page, *options, path])
        magic, dimensions, maximum, pixels = data.split(b'\n', 3)
        width, height = map(int, dimensions.split())
        assert magic == b'P6' and maximum == b'255' and len(pixels) == width * height * 3
        return width, height, pixels

    def gs_raster(path, page=1):
        data = run([args.gs, '-q', '-dSAFER', '-dBATCH', '-dNOPAUSE', '-dUseCropBox', '-sDEVICE=ppmraw',
                    '-r96', f'-dFirstPage={page}', f'-dLastPage={page}', '-sOutputFile=-', path])
        fields, rest = [], data
        while len(fields) < 4:  # P6 header tokens; Ghostscript adds '#' comment lines
            line, rest = rest.split(b'\n', 1)
            if not line.startswith(b'#'):
                fields += line.split()
        magic, width, height, maximum = fields[0], int(fields[1]), int(fields[2]), fields[3]
        assert magic == b'P6' and maximum == b'255' and len(rest) == width * height * 3
        return width, height, rest

    def changed_outside(before, after, x0, x1, y0, y1):
        width, height = before[:2]
        return sum(before[2][(y*width+x)*3:(y*width+x)*3+3] != after[2][(y*width+x)*3:(y*width+x)*3+3]
                   for y in range(height) for x in range(width)
                   if not (x0 <= x <= x1 and y0 <= y <= y1))

    version = subprocess.run([args.pdftoppm, '-v'], capture_output=True, text=True, check=True)
    report = dict(scope='generated_Poppler_export_interoperability_only',
                  binary_version=run([binary, '--version']).decode().strip(),
                  binary_sha256=hashlib.sha256(args.binary.read_bytes()).hexdigest(),
                  poppler=(version.stdout + version.stderr).splitlines()[0], cases=[],
                  unqualified=['interactive external-viewer editing', 'physical printer output',
                               'Windows Poppler execution', 'genuine secure region baking'])
    with tempfile.TemporaryDirectory(prefix='dpdf-poppler-') as directory:
        root = Path(directory)
        image = root / 'synthetic-mark.png'
        image.write_bytes(fixture.png(120, 80))
        original_image = hashlib.sha256(image.read_bytes()).digest()
        for cropped in (False, True):
            for rotation in (0, 90, 180, 270):
                case = root / f'crop-{cropped}-rotation-{rotation}'
                case.mkdir()
                original = case / 'original.pdf'
                original.write_bytes(fixture.sample.make_pdf(1, rotation=rotation, cropped=cropped))
                original_hash = hashlib.sha256(original.read_bytes()).digest()
                marked, placements = case / 'marked.pdf', case / 'placements.json'
                placements.write_text(json.dumps([dict(page=1, image=str(image), opacity=.7,
                    geometry=dict(x_mm=25, y_mm=40, width_mm=40, height_mm=20))]))
                run([binary, '--overlay', original, marked, placements])
                assert text(original) == text(marked), (cropped, rotation, 'text changed')
                before, after = raster(original), raster(marked)
                assert before[:2] == after[:2] and before[2] != after[2]
                width, height = before[:2]
                x0, x1 = 25 / 25.4 * 96 - 2, 65 / 25.4 * 96 + 2
                y0, y1 = 40 / 25.4 * 96 - 2, 60 / 25.4 * 96 + 2
                outside = sum(before[2][(y*width+x)*3:(y*width+x)*3+3] !=
                              after[2][(y*width+x)*3:(y*width+x)*3+3]
                              for y in range(height) for x in range(width)
                              if not (x0 <= x <= x1 and y0 <= y <= y1))
                assert outside == 0, (cropped, rotation, outside)
                # Ghostscript independently renders the same placement and leaves the rest unchanged.
                gs_before, gs_after = gs_raster(original), gs_raster(marked)
                assert gs_before[:2] == gs_after[:2], (cropped, rotation, 'Ghostscript page size')
                assert gs_before[2] != gs_after[2], (cropped, rotation, 'Ghostscript shows no mark')
                gs_outside = changed_outside(gs_before, gs_after, x0, x1, y0, y1)
                assert gs_outside == 0, (cropped, rotation, 'Ghostscript outside pixels', gs_outside)
                model = dict(schema_version=2, workspace='aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee',
                    revisions=[dict(id=1, label='Revision 1'), dict(id=2, label='Revision 2')],
                    current=2, visible=True, filter='all', remarks=[
                        dict(id=1, page=0, revision=1, kind='note', text='Generated review note',
                             bounds=dict(x=.72,y=.7,width=.04,height=.04)),
                        dict(id=2, page=0, revision=2, kind='highlight', text='Generated highlight',
                             bounds=dict(x=.1,y=.4,width=.4,height=.05)),
                        dict(id=3, page=0, revision=2, kind='underline', text='Generated underline',
                             bounds=dict(x=.1,y=.5,width=.4,height=.05))])
                recipe = case / 'review.json'
                recipe.write_text(json.dumps(model))
                visible = case / 'visible.pdf'
                run([binary, '--review', 'export', marked, visible, recipe, 'visible'])
                assert raster(visible)[2] != after[2]
                assert raster(visible, hide=True) == after
                hidden_model = copy.deepcopy(model)
                hidden_model['visible'] = False
                recipe.write_text(json.dumps(hidden_model))
                hidden = case / 'hidden.pdf'
                run([binary, '--review', 'export', visible, hidden, recipe, 'current'])
                clean = case / 'clean.pdf'
                run([binary, '--review', 'export', visible, clean, recipe, 'clean'])
                assert raster(hidden) == after and raster(clean) == after
                assert text(hidden) == text(marked) == text(clean)
                assert gs_raster(visible)[2] != gs_after[2], (cropped, rotation, 'Ghostscript hides visible remarks')
                assert gs_raster(hidden) == gs_after, (cropped, rotation, 'Ghostscript hidden copy differs')
                assert gs_raster(clean) == gs_after, (cropped, rotation, 'Ghostscript clean copy differs')
                assert hashlib.sha256(original.read_bytes()).digest() == original_hash
                report['cases'].append(dict(cropped=cropped, rotation=rotation, status='PASS',
                                            outside_changed_pixels=outside,
                                            checks=['overlay physical placement/alpha/text', 'visible native remarks',
                                                    'hide annotations', 'hidden remarks', 'clean copy retains marks']))
                print(f'PASS: Poppler/Ghostscript crop={cropped}, rotation={rotation}: mark geometry/text, visible/hidden/clean remarks', flush=True)
        original = root / 'contract-10-pages.pdf'
        original.write_bytes(fixture.sample.make_pdf(10))
        contract_hash = hashlib.sha256(original.read_bytes()).digest()
        replacement = root / 'signed-page-copy.pdf'
        run([binary, '--assemble', 'replace', original, replacement, '10', '1', image])
        source_text = text(original).split(b'\f')
        output_text = text(replacement).split(b'\f')
        assert len(source_text) == len(output_text) == 11
        assert source_text[:9] == output_text[:9]
        for page in range(1, 10):
            assert raster(original, page) == raster(replacement, page), f'Untouched page {page} changed'
        assert raster(original, 10) != raster(replacement, 10)
        assert b'payment due' in source_text[9] and not output_text[9].strip()
        assert hashlib.sha256(image.read_bytes()).digest() == original_image
        assert hashlib.sha256(original.read_bytes()).digest() == contract_hash
        report['cases'].append(dict(name='contract page-10 replacement', status='PASS',
                                    checks=['all pages 1–9 identical in pixels and text', 'page 10 replaced']))
        print('PASS: Poppler signed-page replacement preserves pixels and text on every page from 1 to 9', flush=True)

        # Page operations: each output page reads and renders exactly like the source
        # page it came from in Poppler, every retained bookmark targets that page, and
        # Ghostscript independently opens and renders the same page count.
        appendix = root / 'appendix-4-pages.pdf'
        appendix.write_bytes(fixture.sample.make_pdf(4, title='dPDF appendix'))
        appendix_hash = hashlib.sha256(appendix.read_bytes()).digest()

        def page_text(path, page):
            return text(path).split(b'\f')[page - 1]

        def bookmarks(path):
            xml = run([args.pdftohtml, '-xml', '-stdout', '-i', '-q', path])
            # An item with no page is a broken destination in this corpus.
            return [(item.text, item.get('page')) for item in ET.fromstring(xml).iter('item')]

        def ghostscript_pages(path):
            output = run([args.gs, '-q', '-dSAFER', '-dBATCH', '-dNOPAUSE', '-sDEVICE=png16m', '-r24',
                          '-sOutputFile=' + str(root / 'gs-%03d.png'), path])
            pages = sorted(root.glob('gs-*.png'))
            for page in pages:
                page.unlink()
            assert b'Error' not in output, output
            return len(pages)

        def same(name, output, mapping, replaced=None):
            assert len(text(output).split(b'\f')) == len(mapping) + 1, name
            for index, (source, page) in enumerate(mapping, 1):
                assert page_text(output, index) == page_text(source, page), f'{name} page {index} text'
                assert raster(output, index) == raster(source, page), f'{name} page {index} pixels'
            # Primary outline order stays fixed even when pages move. Extraction
            # starts a clean catalog and a replacement inherits its logical slot.
            positions = {page: index for index, (source, page) in enumerate(mapping, 1)
                         if source == original and name != 'extract'}
            if replaced is not None:
                positions[replaced] = replaced
            expected = [(f'Page {page}', str(positions[page])) for page in sorted(positions)]
            actual = bookmarks(output)
            assert actual == expected, (name, 'bookmarks', actual, expected)
            assert ghostscript_pages(output) == len(mapping), f'{name} Ghostscript page count'
            assert hashlib.sha256(original.read_bytes()).digest() == contract_hash
            assert hashlib.sha256(appendix.read_bytes()).digest() == appendix_hash
            report['cases'].append(dict(name=name, status='PASS', pages=len(mapping),
                                        bookmarks=len(actual)))
            print(f'PASS: Poppler/Ghostscript {name}: pages, text, pixels and bookmark targets match the sources', flush=True)

        output = root / 'operation.pdf'
        run([binary, '--assemble', 'merge', original, output, '', '', appendix])
        same('merge', output, [(original, page) for page in range(1, 11)] + [(appendix, page) for page in range(1, 5)])
        run([binary, '--assemble', 'insert', original, output, '3', '', appendix])
        same('insert', output, [(original, 1), (original, 2)] + [(appendix, page) for page in range(1, 5)]
             + [(original, page) for page in range(3, 11)])
        run([binary, '--assemble', 'extract', original, output, '9,2,5', ''])
        same('extract', output, [(original, 9), (original, 2), (original, 5)])
        run([binary, '--assemble', 'reorder', original, output, '10,1-9', ''])
        same('reorder', output, [(original, 10)] + [(original, page) for page in range(1, 10)])
        run([binary, '--assemble', 'remove', original, output, '4-6', ''])
        same('remove', output, [(original, page) for page in (1, 2, 3, 7, 8, 9, 10)])
        run([binary, '--assemble', 'replace', original, output, '7', '2', appendix])
        same('replace', output, [(original, page) for page in range(1, 7)] + [(appendix, 2)]
             + [(original, page) for page in range(8, 11)], replaced=7)

        # Two filled forms whose field font is /Helv in both: qpdf renames the second
        # copy's resource to /Helv_1, and the appearance must still draw its value.
        def filled_form(path, value):
            appearance = f'/Tx BMC BT /Helv 12 Tf 0 g 2 6 Td ({value}) Tj ET EMC'.encode()
            title = f'BT /F1 18 Tf 60 740 Td (Form for {value}) Tj ET'.encode()
            path.write_bytes(fixture.sample.write_pdf([
                b'<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R] /DA (/Helv 12 Tf 0 g) '
                b'/DR << /Font << /Helv 4 0 R >> >> >> >>',
                b'<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
                # The page names its font /F1, so Poppler cannot borrow /Helv from the page.
                b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> '
                b'/Annots [5 0 R] /Contents 7 0 R >>',
                b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
                f'<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /V ({value}) /DA (/Helv 12 Tf 0 g) '
                f'/Rect [60 650 260 670] /F 4 /P 3 0 R /AP << /N 6 0 R >> >>'.encode(),
                b'<< /Type /XObject /Subtype /Form /BBox [0 0 200 20] /Resources << /Font << /Helv 4 0 R >> >> '
                b'/Length %d >>\nstream\n' % len(appearance) + appearance + b'\nendstream',
                b'<< /Length %d >>\nstream\n' % len(title) + title + b'\nendstream']))
            return path

        first = filled_form(root / 'form-first.pdf', 'Ana Novak')
        second = filled_form(root / 'form-second.pdf', 'Bo Lee')
        run([binary, '--assemble', 'merge', first, output, '', '', second])
        assert raster(output, 1) == raster(first) and raster(output, 2) == raster(second), \
            'Merged form lost a field appearance in Poppler'
        run([binary, '--assemble', 'replace', first, output, '1', '1', second])
        assert raster(output, 1) == raster(second), 'Replacement form page lost its field appearance in Poppler'
        print('PASS: Poppler draws filled field values from both forms after merge and page replacement', flush=True)

        for operation, angle in (('rotate-left', 270), ('rotate-right', 90)):
            reference = root / 'rotated.pdf'
            reference.write_bytes(fixture.sample.make_pdf(10, rotation=angle))
            run([binary, '--assemble', operation, original, output, '1', ''])
            for render in (raster, gs_raster):
                assert render(output, 1) == render(reference, 1), (operation, render.__name__, 'angle')
                assert render(output, 2) == render(original, 2), (operation, render.__name__, 'untouched')
            assert bookmarks(output) == bookmarks(original)
            assert hashlib.sha256(original.read_bytes()).digest() == contract_hash
            report['cases'].append(dict(name=operation, status='PASS', rotation=angle))
            print(f'PASS: {operation} matches {angle} degrees in both renderers, page 2 unchanged', flush=True)
    report['status'] = 'PASS'
    if args.output:
        args.output.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
