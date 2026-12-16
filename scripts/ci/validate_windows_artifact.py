"""Verify a published Windows portable artifact with isolated, noninteractive suites."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

from artifact_cache import digest
from validate_windows import admission, clean_fixtures, environment, git, load_block_report, plan
from windows_job import run


JOB_LIMIT = 1024 ** 3
MINIMUM_AVAILABLE = JOB_LIMIT + 512 * 1024 ** 2
CHECKS = ('reader', 'pages', 'marks', 'overlays', 'page-units', 'review', 'aliases',
          'geometry', 'engine-paths', 'render-tiles', 'block-probe')


def extract_runtime(archive, expected, root):
    with archive.open('rb') as stream:
        if hashlib.file_digest(stream, 'sha256').hexdigest() != expected:
            raise ValueError('Portable ZIP SHA-256 mismatch')
        stream.seek(0)
        with zipfile.ZipFile(stream) as package:
            staged = set()
            for entry in package.infolist():
                # Only the flat application runtime is needed by these suites.
                name = entry.filename.lower()
                if not re.fullmatch(r'[a-z0-9][a-z0-9_.-]*\.dll|dpdf\.exe|qpdf\.exe', name):
                    continue
                if name in staged:
                    raise ValueError(f'Duplicate runtime member: {name}')
                with package.open(entry) as source, (root / name).open('xb') as destination:
                    shutil.copyfileobj(source, destination)
                staged.add(name)
    if not {'dpdf.exe', 'pdfium.dll', 'qpdf.exe'} <= staged:
        raise ValueError('Portable ZIP is missing required runtime files')
    return {name: digest(root / name) for name in sorted(staged)}


def portable_plan(service, only):
    tests = [test for test in service if test[0] in CHECKS]
    if tuple(name for name, _, _ in tests) != CHECKS:
        raise RuntimeError('Published portable suite no longer matches the service plan')
    if only is None:
        return tests
    if not only or set(only) - set(CHECKS):
        raise ValueError('Select at least one known portable check')
    return [test for test in tests if test[0] in only]


def check_provenance(data, expected, commit):
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError('Build provenance SHA-256 mismatch')
    provenance = json.loads(data)
    identity = provenance['identity']
    if (identity['source_commit'] != commit or identity['target'] != 'x86_64-pc-windows-msvc'
            or identity['profile'] != 'release'):
        raise ValueError('Published build source, target or profile mismatch')
    return provenance


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--zip', required=True, type=Path)
    parser.add_argument('--zip-sha256', required=True)
    parser.add_argument('--provenance', required=True, type=Path)
    parser.add_argument('--provenance-sha256', required=True)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--only', action='append', choices=CHECKS,
                        help='Run selected checks for diagnosis only. Repeat for multiple checks.')
    args = parser.parse_args()
    source, output = args.source.resolve(), args.output.resolve()
    if output.is_relative_to(source):
        parser.error('Write evidence outside the source checkout')
    output.mkdir(parents=True, exist_ok=False)
    report = dict(schema=1, lane='published-portable', source_commit=args.commit,
                  zip_sha256=args.zip_sha256, provenance_sha256=args.provenance_sha256,
                  job_memory_limit_bytes=JOB_LIMIT, minimum_available_bytes=MINIMUM_AVAILABLE,
                  status='FAIL', checks=[], unqualified=['build and Rust unit tests',
                      'interactive desktop', 'installation and registration', 'printing'])
    if args.only:
        report['lane'] = 'portable-diagnostic'
        report['unqualified'].append('complete portable validation')
        report['omitted_checks'] = [name for name in CHECKS if name not in args.only]
    workspace = None
    try:
        if os.name != 'nt' or sys.maxsize <= 2**32:
            raise RuntimeError('This lane requires native 64-bit Windows')
        if git(source, 'rev-parse', 'HEAD') != args.commit or git(
                source, 'status', '--porcelain', '--untracked-files=all'):
            raise ValueError('The fixture checkout must be clean and match the release commit')
        provenance = check_provenance(args.provenance.read_bytes(), args.provenance_sha256, args.commit)
        report['artifact_identity'] = provenance['identity']
        workspace = tempfile.TemporaryDirectory(prefix='dpdf-artifact-')
        root = Path(workspace.name).resolve()
        if len(str(root / 'dpdf.exe').encode('utf-16-le')) // 2 >= 260:
            raise ValueError('Published artifact validation needs a shorter local TEMP path')
        env = environment(root, root / 'unused-target')
        report['runtime_sha256'] = extract_runtime(args.zip, args.zip_sha256, root)
        report['binary_sha256'] = report['runtime_sha256']['dpdf.exe']
        if report['binary_sha256'] != provenance['binary_sha256']:
            raise ValueError('Portable executable does not match published build provenance')
        binary, pdfium, qpdf = (root / name for name in ('dpdf.exe', 'pdfium.dll', 'qpdf.exe'))
        env.update(DPDF_PDFIUM_LIBRARY=str(pdfium), DPDF_QPDF_BINARY=str(qpdf))
        probe = output / 'block-probe.json'
        service = plan(source, binary, pdfium, qpdf, 'service', probe_report=probe, raster_reports=output)
        for name, command, timeout in portable_plan(service, args.only):
            report['active_check'] = name
            start = time.monotonic()
            resources = admission(0, minimum_available=MINIMUM_AVAILABLE,
                                  minimum_commit_headroom=MINIMUM_AVAILABLE)
            log = output / 'logs' / (name + '.log')
            print(f'Running {name}', flush=True)
            code = run(command, source, env, log, timeout, memory_limit=JOB_LIMIT)
            if name == 'block-probe' and code == 0:
                code = int(load_block_report(probe, report['binary_sha256'])['status'] != 'PASS')
            usage = json.loads(log.with_suffix('.log.memory.json').read_text(encoding='utf-8'))
            skipped = [line.strip() for line in log.read_text(encoding='utf-8', errors='replace').splitlines()
                       if line.startswith('SKIP:')]
            report['checks'].append(dict(name=name, exit_code=code, seconds=round(time.monotonic() - start, 3),
                                         admission=resources, memory=usage, optional_skips=skipped))
            report['unqualified'].extend(skipped)
            report.pop('active_check')
        if git(source, 'rev-parse', 'HEAD') != args.commit or git(
                source, 'status', '--porcelain', '--untracked-files=all'):
            raise RuntimeError('Published portable validation changed the source checkout')
        if all(check['exit_code'] == 0 for check in report['checks']):
            report['status'] = 'PASS'
    except (OSError, ValueError, KeyError, RuntimeError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        report['error'] = str(error)
        print(f'Published portable validation failed: {error}', flush=True)
    finally:
        if workspace is not None:
            clean_fixtures(workspace, report)
        report['finished_at'] = datetime.now(timezone.utc).isoformat()
        (output / 'artifact-report.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    return 0 if report['status'] == 'PASS' else 1


if __name__ == '__main__':
    raise SystemExit(main())
