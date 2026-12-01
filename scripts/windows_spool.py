#!/usr/bin/env python3
"""Read an operator-selected Windows queue during one generated print trial."""

import argparse
import ctypes
from contextlib import closing
from ctypes import wintypes
import json
import subprocess
import sys
import time
from typing import NamedTuple


MAX_JOBS = 64
MAX_BUFFER_BYTES = 2 * 1024 * 1024
ERROR_INSUFFICIENT_BUFFER = 122


class SystemTime(ctypes.Structure):
    # SYSTEMTIME is eight WORD fields. The observer retains only the layout.
    _fields_ = [('words', ctypes.c_uint16 * 8)]


class JobInfo2(ctypes.Structure):
    _fields_ = [
        ('job_id', ctypes.c_uint32),
        ('printer', ctypes.c_void_p),
        ('machine', ctypes.c_void_p),
        ('user', ctypes.c_void_p),
        ('document', ctypes.c_wchar_p),
        ('notify', ctypes.c_void_p),
        ('datatype', ctypes.c_wchar_p),
        ('processor', ctypes.c_void_p),
        ('parameters', ctypes.c_void_p),
        ('driver', ctypes.c_void_p),
        ('devmode', ctypes.c_void_p),
        ('status_text', ctypes.c_void_p),
        ('security', ctypes.c_void_p),
        ('status_mask', ctypes.c_uint32),
        ('priority', ctypes.c_uint32),
        ('position', ctypes.c_uint32),
        ('start_time', ctypes.c_uint32),
        ('until_time', ctypes.c_uint32),
        ('total_pages', ctypes.c_uint32),
        ('size', ctypes.c_uint32),
        ('submitted', SystemTime),
        ('time', ctypes.c_uint32),
        ('pages_printed', ctypes.c_uint32),
    ]


class Sample(NamedTuple):
    job_id: int
    datatype: str | None
    status_mask: int
    size: int


def summarize(snapshots):
    """One exact-title job may supply the measurement even if it leaves the queue."""
    job_id = None
    datatype = None
    status_mask = count = max_bytes = 0
    for snapshot in snapshots:
        if len(snapshot) > 1:
            return {'status': 'unavailable', 'reason': 'ambiguous_title'}
        if not snapshot:
            continue
        sample, = snapshot
        if job_id is not None and job_id != sample.job_id:
            return {'status': 'unavailable', 'reason': 'ambiguous_title'}
        job_id = sample.job_id
        datatype = sample.datatype or datatype
        status_mask |= sample.status_mask
        max_bytes = max(max_bytes, sample.size)
        count += 1
    if job_id is None:
        return {'status': 'unavailable', 'reason': 'job_not_observed'}
    result = dict(job_id=job_id, datatype=datatype, observed_status_mask=status_mask,
                  matching_samples=count)
    if not max_bytes:
        return dict(result, status='unavailable', reason='no_positive_spool_size')
    return dict(result, status='observed', max_observed_spool_bytes=max_bytes)


def matching_samples(jobs, title):
    return [Sample(job.job_id, job.datatype, job.status_mask, job.size)
            for job in jobs if job.document == title]


def native_snapshots(queue, title, seconds, interval):
    api = ctypes.WinDLL('winspool.drv', use_last_error=True)
    word = ctypes.c_uint32
    api.OpenPrinterW.argtypes = [wintypes.LPWSTR, ctypes.POINTER(wintypes.HANDLE), ctypes.c_void_p]
    api.ClosePrinter.argtypes = [wintypes.HANDLE]
    api.EnumJobsW.argtypes = [wintypes.HANDLE, word, word, word, ctypes.c_void_p,
                            word, ctypes.POINTER(word), ctypes.POINTER(word)]
    for function in (api.OpenPrinterW, api.ClosePrinter, api.EnumJobsW):
        function.restype = wintypes.BOOL

    handle = wintypes.HANDLE()
    if not api.OpenPrinterW(queue, ctypes.byref(handle), None):
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        deadline = time.monotonic() + seconds
        buffer = None
        capacity = 0
        while time.monotonic() < deadline:
            needed = word()
            returned = word()
            for _ in range(3):
                if api.EnumJobsW(handle, 0, MAX_JOBS + 1, 2, buffer, capacity,
                                 ctypes.byref(needed), ctypes.byref(returned)):
                    break
                error = ctypes.get_last_error()
                if error != ERROR_INSUFFICIENT_BUFFER:
                    raise ctypes.WinError(error)
                if needed.value <= capacity or needed.value > MAX_BUFFER_BYTES:
                    raise ValueError('queue_buffer_limit')
                capacity = needed.value
                buffer = ctypes.create_string_buffer(capacity)
            else:
                raise ValueError('queue_changed_during_read')
            count = returned.value
            if count > MAX_JOBS or count * ctypes.sizeof(JobInfo2) > capacity:
                raise ValueError('queue_size_limit')
            jobs = (JobInfo2 * count).from_buffer(buffer) if count else ()
            yield matching_samples(jobs, title)
            # Release the buffer view before the next allocation or call.
            jobs = None
            remaining = deadline - time.monotonic()
            if remaining > 0:
                time.sleep(min(interval, remaining))
    finally:
        api.ClosePrinter(handle)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--queue', required=True, help='Exact locally installed test queue')
    parser.add_argument('--title', required=True, help='Exact generated fixture basename, including .pdf')
    parser.add_argument('--seconds', type=int, default=30)
    parser.add_argument('--interval-ms', type=int, default=250)
    parser.add_argument('--worker', action='store_true', help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    if sys.platform != 'win32':
        parser.error('Windows is required')
    if not args.queue.strip() or not args.title.strip():
        parser.error('Queue and title must both be nonempty')
    if not 1 <= args.seconds <= 90 or not 100 <= args.interval_ms <= 2000:
        parser.error('Use 1–90 seconds and a sampling interval of 100–2000 ms')
    if args.worker:
        try:
            with closing(native_snapshots(args.queue, args.title, args.seconds, args.interval_ms / 1000)) as samples:
                print(json.dumps(summarize(samples)))
        except OSError as error:
            print(json.dumps(dict(status='unavailable', reason='windows_spooler_error',
                                  winerror=getattr(error, 'winerror', None))))
        except ValueError as error:
            print(json.dumps(dict(status='unavailable', reason=str(error))))
        return
    # Winspool calls are synchronous. Bound the operator command even if the driver stalls.
    try:
        completed = subprocess.run([sys.executable, __file__, *argv, '--worker'], check=True,
                                   capture_output=True, text=True, timeout=args.seconds + 10)
        result = json.loads(completed.stdout)
    except subprocess.TimeoutExpired:
        result = dict(status='unavailable', reason='spooler_read_timed_out')
    print(json.dumps(dict(result, schema=1, scope='spooler_samples_only',
                          requested_seconds=args.seconds, interval_ms=args.interval_ms), indent=2))


if __name__ == '__main__':
    main(sys.argv[1:])
