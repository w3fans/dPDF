"""Bind tag packaging to the existing native validation run for that commit."""
import json
import os
import re
import subprocess
import time


WORKFLOW = '.github/workflows/windows-validation.yml'


def select_run(runs, repo, tag, commit):
    matches = [run['id'] for run in runs
               if run['path'] == WORKFLOW and run['event'] == 'push'
               and run['head_branch'] == tag and run['head_sha'] == commit
               and (run.get('head_repository') or {}).get('full_name') == repo]
    if len(matches) > 1:
        raise ValueError('Multiple validation runs matched the exact tag and commit')
    return matches[0] if matches else None


def wait_for_success(repo, run):
    deadline = time.monotonic() + 5700
    endpoint = f'repos/{repo}/actions/runs/{run}'
    while True:
        result = json.loads(subprocess.check_output(['gh', 'api', endpoint], timeout=30))
        if result['status'] == 'completed':
            if result['conclusion'] == 'success':
                return
            raise RuntimeError(f'Tagged Windows validation {run} ended {result["conclusion"]}; no installer build started')
        if time.monotonic() >= deadline:
            raise TimeoutError(f'Tagged Windows validation {run} is still running; no installer build started')
        time.sleep(30)


def main():
    repo, tag, commit = (os.environ[key] for key in ('GITHUB_REPOSITORY', 'GITHUB_REF_NAME', 'GITHUB_SHA'))
    if (os.environ.get('GITHUB_EVENT_NAME') != 'push'
            or os.environ.get('GITHUB_REF') != f'refs/tags/{tag}'
            or not re.fullmatch(r'v\d+\.\d+\.\d+(?:-beta\.[1-9]\d*)?', tag)
            or not re.fullmatch(r'[0-9a-f]{40}', commit)):
        raise ValueError('An exact pushed release tag is required')
    endpoint = (f'repos/{repo}/actions/workflows/windows-validation.yml/runs'
                f'?head_sha={commit}&event=push&per_page=30')
    # The validation workflow may register shortly after the packaging workflow.
    for _ in range(12):
        listing = json.loads(subprocess.check_output(['gh', 'api', endpoint], timeout=30))
        run = select_run(listing['workflow_runs'], repo, tag, commit)
        if run is not None:
            break
        time.sleep(10)
    else:
        raise RuntimeError('No matching tagged Windows validation appeared; no installer build started')
    print(f'Waiting for existing Windows validation {run} for {tag}', flush=True)
    wait_for_success(repo, run)
    with open(os.environ['GITHUB_OUTPUT'], 'a', encoding='utf-8') as output:
        output.write(f'run_id={run}\n')


if __name__ == '__main__':
    main()
