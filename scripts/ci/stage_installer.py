"""Hand the exact tested Windows executable to the installer in the same tag run."""
import json
import os
from pathlib import Path
import shutil

import artifact_cache


def stage(cache, report_path, destination, commit, tag, run_url, attempt):
    report = json.loads(report_path.read_text(encoding='utf-8'))
    identity = report['artifact_identity']
    if (report['status'] != 'PASS' or report['lane'] != 'hosted'
            or report['source_commit'] != commit or identity['source_commit'] != commit
            or report['source_ref'] != tag or report['run_url'] != run_url
            or report['run_attempt'] != attempt):
        raise ValueError('Expected successful hosted validation from this exact tag run')
    binary = artifact_cache.load(cache, identity)
    if binary is None or artifact_cache.digest(binary) != report['binary_sha256']:
        raise ValueError('The tested Windows executable is missing or changed')
    # Preserve the layout accepted by build_windows.reuse_hosted. That verifier
    # checks all required suites, toolchain, adapter and bytes on the clean runner.
    (destination / 'release').mkdir(parents=True)
    shutil.copyfile(binary, destination / 'release/dpdf.exe')
    shutil.copyfile(report_path, destination / 'report.json')


if __name__ == '__main__':
    env = os.environ
    cache = Path(env['RUNNER_TEMP'])
    stage(cache, Path(env['VALIDATION_REPORT_DIR']) / 'report.json', cache / 'installer-input',
          env['VALIDATED_COMMIT'], env['GITHUB_REF_NAME'],
          f"https://github.com/{env['GITHUB_REPOSITORY']}/actions/runs/{env['GITHUB_RUN_ID']}",
          env['GITHUB_RUN_ATTEMPT'])
