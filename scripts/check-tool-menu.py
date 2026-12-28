#!/usr/bin/env python3
"""Exercise the compact menu and document-specific fields on a private X display."""
import argparse
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=Path('target/release/dpdf'))
    parser.add_argument('--pdfium', type=Path, required=True)
    parser.add_argument('--xvfb', default='Xvfb')
    parser.add_argument('--menus-only', action='store_true', help='Check menus without xsel field readback')
    args = parser.parse_args()
    if not args.menus_only and not shutil.which('xsel'):
        parser.error('Install xsel for field readback or use --menus-only')
    scripts = Path(__file__).resolve().parent
    sample = runpy.run_path(str(scripts / 'make-sample.py'))['make_pdf']
    display = runpy.run_path(str(scripts / 'private-display.py'))['display']
    with tempfile.TemporaryDirectory(prefix='dpdf-tool-menu-') as tmp:
        folder = Path(tmp)
        files = [folder / 'first.pdf', folder / 'second.pdf']
        for pdf in files:
            pdf.write_bytes(sample(6))
        # Printer discovery only. Keep both discovery and submission off CUPS.
        for name, body in [('lpstat', 'echo found >> "$PROBE"'), ('lp', 'exit 1')]:
            helper = folder / name
            helper.write_text('#!/bin/sh\n' + body + '\n')
            helper.chmod(0o700)
        probe = folder / 'discovery'
        with display(folder, args.xvfb) as env:
            env.update(DPDF_PDFIUM_LIBRARY=str(args.pdfium.resolve()), SLINT_SCALE_FACTOR='1',
                       PROBE=str(probe), PATH=tmp + os.pathsep + env['PATH'], GTK_PRINT_BACKENDS='file')

            def x(*parts):
                return subprocess.run(['xdotool', *parts], env=env, check=True, timeout=12,
                                      text=True, capture_output=True).stdout.strip()

            def click(a, b):
                x('mousemove', '--window', window, str(a), str(b), 'click', '1')
                time.sleep(0.35)

            def field(a, b, suffix):
                click(a, b)
                x('key', 'End')
                x('type', '--delay', '50', suffix)
                x('key', 'ctrl+a', 'ctrl+c')
                time.sleep(0.2)
                return subprocess.check_output(['xsel', '--clipboard', '--output'],
                                               env=env, timeout=4, text=True)

            def options(count):
                click(881, 18)
                click(770, 360)
                for _ in range(50):
                    if probe.exists() and len(probe.read_text().splitlines()) >= count:
                        return
                    time.sleep(0.1)
                raise AssertionError('Print options did not start printer discovery')

            child = subprocess.Popen([str(args.binary.resolve()), *files], env=env)
            try:
                window = x('search', '--sync', '--onlyvisible', '--pid', str(child.pid),
                           '--name', 'second.pdf').splitlines()[-1]
                x('windowsize', '--sync', window, '900', '540')
                x('windowfocus', window)
                time.sleep(0.8)
                def expect_tab(name):
                    for _ in range(40):
                        if name in x('getwindowname', window):
                            return
                        time.sleep(0.1)
                    raise AssertionError(f'Document list failed to activate {name}')

                # Fixed 900×540 logical layout at 100% scale.
                click(610, 18)
                click(407, 58)
                expect_tab('first.pdf')
                click(310, 18)
                expect_tab('second.pdf')
                if not args.menus_only:
                    click(881, 18)
                    click(770, 200)
                    assert field(620, 85, '2') == '12', 'Page tools did not accept input'
                    click(310, 18)
                    assert field(620, 85, '3') == '123', 'Reselecting the active tab lost its draft'
                    click(150, 18)
                    click(881, 18)
                    click(770, 200)
                    assert field(620, 85, '4') == '14', 'Source range carried over to a different PDF'
                    print('PASS: active tab preserves draft, another document gets fresh page fields', flush=True)
                else:
                    click(150, 18)
                expect_tab('first.pdf')
                options(1)
                if not args.menus_only:
                    assert field(220, 82, '2-5') == '2-5', 'Could not edit the print range'
                click(310, 18)
                options(2)
                if not args.menus_only:
                    assert field(220, 82, '3') == '3', 'Print range carried over to a different PDF'
                print('PASS: compact Print options starts printer discovery in both documents')
                click(610, 18)
                click(586, 92)
                expect_tab('first.pdf')
                print('PASS: the document list selects and closes the requested tab')
            finally:
                child.terminate()
                child.wait(timeout=8)


if __name__ == '__main__':
    main()
