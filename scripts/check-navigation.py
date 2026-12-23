#!/usr/bin/env python3
"""Exercise reading keys and PDF links in an isolated real window."""
import argparse
import importlib.util
import os
from pathlib import Path
import subprocess
import tempfile
import time


def module(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def linked_pdf(sample, pages=6):
    """Page 1 links to the last page by name, to a web address and to a file."""
    first = 9
    kids = ' '.join(f'{first + index} 0 R' for index in range(pages))
    page = '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >>'

    def link(number, target):
        bottom = 800 - 80 * number + 10
        return f'<< /Type /Annot /Subtype /Link /Rect [60 {bottom} 300 {bottom + 60}] {target} >>'.encode()

    return sample.write_pdf([
        b'<< /Type /Catalog /Pages 2 0 R /Names 3 0 R >>',
        f'<< /Type /Pages /Count {pages} /Kids [{kids}] >>'.encode(),
        b'<< /Dests 4 0 R >>',
        f'<< /Names [(end) [{first + pages - 1} 0 R /Fit]] >>'.encode(),
        b'[6 0 R 7 0 R 8 0 R]',
        link(1, '/A << /S /GoTo /D (end) >>'),
        link(2, '/A << /S /URI /URI (https://example.invalid/reader) >>'),
        link(3, '/A << /S /URI /URI (file:///etc/hostname) >>'),
        f'{page} /Annots 5 0 R >>'.encode(),
        *[f'{page} >>'.encode()] * (pages - 1),
    ])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('target/release/dpdf'))
    parser.add_argument('--pdfium', type=Path, required=True)
    parser.add_argument('--xvfb', default='Xvfb')
    args = parser.parse_args()
    sample = module('sample_navigation', 'make-sample.py')
    private = module('display_navigation', 'private-display.py')
    with tempfile.TemporaryDirectory(prefix='dpdf-navigation-acceptance-') as directory:
        folder = Path(directory)
        fixture = folder / 'Linked fixture.pdf'
        fixture.write_bytes(linked_pdf(sample))
        original = fixture.read_bytes()
        # Record what would reach the desktop opener without starting a browser.
        opener, opened = folder / 'bin' / 'xdg-open', folder / 'opened.txt'
        opener.parent.mkdir()
        opener.write_text(f'#!/bin/sh\nprintf "%s\\n" "$@" >> "{opened}"\n')
        opener.chmod(0o755)
        with private.display(folder, args.xvfb) as env:
            env.update(DPDF_SMOKE_NAVIGATION='1', DPDF_PDFIUM_LIBRARY=str(args.pdfium.resolve()),
                       PATH=f'{opener.parent}{os.pathsep}{env["PATH"]}',
                       DBUS_SESSION_BUS_ADDRESS='unix:path=' + str(folder / 'no-session-bus'))
            result = subprocess.run([str(args.binary.resolve()), '--smoke-ui', str(fixture)],
                                    env=env, capture_output=True, text=True, encoding='utf-8',
                                    errors='replace', timeout=90)
        print(result.stdout, end='')
        if result.returncode:
            print(result.stderr, end='')
        result.check_returncode()
        if result.stdout.count('navigation: ') != 4:
            raise RuntimeError('Navigation diagnostic did not complete')
        for _ in range(50):
            if opened.exists() and opened.read_text():
                break
            time.sleep(0.1)
        if opened.read_text() != 'https://example.invalid/reader\n':
            raise RuntimeError(f'Unexpected desktop opener input: {opened.read_text()!r}')
        if fixture.read_bytes() != original:
            raise RuntimeError('Navigation diagnostic changed its source PDF')
    print('PASS: reading keys, page links, return and external link policy')


if __name__ == '__main__':
    main()
