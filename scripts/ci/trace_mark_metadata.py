"""Bounded repetition of one generated test inside the native Windows Job Object.

The enclosing validation plan owns the 240-second deadline and process-tree
limits. Stop at the first failed test; repetitions never turn a failure green.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time


def repeat_cases(command, count, runner=subprocess.run, clock=time.monotonic, budget=210):
    if not 1 <= count <= 32:
        raise ValueError('Require 1..32 diagnostic cases')
    started = clock()
    for index in range(count):
        if clock() - started >= budget:
            print(f'INCOMPLETE: diagnostic budget exhausted after {index}/{count} cases', flush=True)
            return 124
        print(f'Metadata contention diagnostic case {index + 1}/{count}', flush=True)
        result = runner(command, check=False)
        if result.returncode:
            print(f'FAIL: case {index + 1}; stopping without retry', flush=True)
            return result.returncode
    print(f'PASS: all {count} unchanged generated contention cases', flush=True)
    return 0


CASE = 'marks::tests::concurrent_usage_and_size_updates_preserve_assets_and_future_metadata'


def diagnostic_command(cargo, target):
    # The preceding unit suite has built the test executable. Ask Cargo once for
    # its exact path, including a cache hit, then run each case in a fresh process.
    events = subprocess.check_output(
        [cargo, 'test', '--locked', '--release', '--bin', 'dpdf', '--no-run',
         '--message-format=json-render-diagnostics'], encoding='utf-8')
    candidates = set()
    for line in events.splitlines():
        event = json.loads(line)
        if (event.get('reason') == 'compiler-artifact' and event.get('executable')
                and event['target']['name'] == 'dpdf' and 'bin' in event['target']['kind']
                and event['profile']['test']):
            candidates.add(Path(event['executable']).resolve())
    if len(candidates) != 1:
        raise ValueError('Expected exactly one dPDF test executable')
    binary = candidates.pop()
    root = Path(target).resolve()
    # Cargo places test executables under deps/ or, with a separate build
    # directory, under build/dpdf/<hash>/out/. Accept only dPDF's own test
    # executable inside this exact target directory.
    if (not binary.is_relative_to(root) or not binary.name.startswith('dpdf-')
            or binary.suffix != '.exe' or not binary.is_file()):
        raise ValueError('Unexpected native test executable')
    command = [str(binary), CASE, '--exact']
    # libtest exits successfully even if a renamed test matches nothing.
    listing = subprocess.check_output([*command, '--list'], encoding='utf-8')
    if f'{CASE}: test' not in listing.splitlines():
        raise ValueError('Missing metadata contention test')
    return [*command, '--nocapture']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cargo', required=True)
    parser.add_argument('--cases', type=int, choices=range(1, 33), default=32)
    args = parser.parse_args()
    if os.name != 'nt':
        raise SystemExit('Invoke only through the approved bounded native Windows validation plan')
    started = time.monotonic()
    command = diagnostic_command(args.cargo, os.environ['CARGO_TARGET_DIR'])
    return repeat_cases(command, args.cases, budget=210 - (time.monotonic() - started))


if __name__ == '__main__':
    raise SystemExit(main())
