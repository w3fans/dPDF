#!/usr/bin/env python3
"""Exercise text selection with a real pointer in an isolated window."""
import argparse
import importlib.util
from pathlib import Path
import subprocess
import tempfile


def module(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def text_pdf(sample):
    content = (b'BT /F1 20 Tf 60 700 Td (alpha beta gamma) Tj 0 -30 Td (second line) Tj ET')
    return sample.write_pdf([
        b'<< /Type /Catalog /Pages 2 0 R >>',
        b'<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
        b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R '
        b'/Resources << /Font << /F1 5 0 R >> >> >>',
        f'<< /Length {len(content)} >>\nstream\n'.encode() + content + b'\nendstream',
        b'<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>',
    ])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('target/release/dpdf'))
    parser.add_argument('--pdfium', type=Path, required=True)
    parser.add_argument('--xvfb', default='Xvfb')
    args = parser.parse_args()
    sample = module('sample_selection', 'make-sample.py')
    private = module('display_selection', 'private-display.py')
    with tempfile.TemporaryDirectory(prefix='dpdf-selection-acceptance-') as directory:
        folder = Path(directory)
        fixture = folder / 'Text fixture.pdf'
        fixture.write_bytes(text_pdf(sample))
        original = fixture.read_bytes()
        with private.display(folder, args.xvfb) as env:
            env.update(DPDF_SMOKE_SELECTION='1', DPDF_PDFIUM_LIBRARY=str(args.pdfium.resolve()),
                       DBUS_SESSION_BUS_ADDRESS='unix:path=' + str(folder / 'no-session-bus'))
            result = subprocess.run([str(args.binary.resolve()), '--smoke-ui', str(fixture)],
                                    env=env, capture_output=True, text=True, encoding='utf-8',
                                    errors='replace', timeout=90)
        print(result.stdout, end='')
        if result.returncode:
            print(result.stderr, end='')
        result.check_returncode()
        if result.stdout.count('selection: ') != 4:
            raise RuntimeError('Selection diagnostic did not complete')
        if fixture.read_bytes() != original:
            raise RuntimeError('Selection diagnostic changed its source PDF')
    print('PASS: drag, word, clear and whole-page text selection')


if __name__ == '__main__':
    main()
