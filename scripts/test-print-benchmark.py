"""Source-safe checks that print measurements cannot hide failed output or mutation."""
from contextlib import closing
import ctypes
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

from print_benchmark import Benchmark, sha256
from windows_spool import JobInfo2, MAX_BUFFER_BYTES, Sample, matching_samples, native_snapshots, summarize


class Measurements(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.root = Path(self.folder.name)
        self.source, self.output = self.root / 'source.pdf', self.root / 'output.pdf'
        self.source.write_bytes(b'%PDF-source-fixture')
        self.benchmark = Benchmark('fixture-virtual-printer', self.source)

    def submit(self):
        self.output.write_bytes(b'%PDF-completed-output-fixture')
        return dict(status='submitted', pages_drawn=[6])

    def measure(self, submit=None, validate=lambda result: None):
        return self.benchmark.measure('page-7', self.source, self.output, [6], 'fit',
                                      submit or self.submit, validate)

    def test_complete_output_identity_sizes_and_saved_report(self):
        self.measure()
        path = self.root / 'artifacts' / 'print.json'
        self.benchmark.write(path)
        report = json.loads(path.read_text())
        self.assertFalse(report['physical_printer_qualified'])
        self.assertEqual(report['scope'], 'generated_virtual_print_only')
        case = report['cases'][0]
        self.assertEqual(case['source_sha256'], sha256(self.source))
        self.assertEqual(case['output_sha256'], sha256(self.output))
        self.assertEqual(case['source_bytes'], self.source.stat().st_size)
        self.assertEqual(case['output_bytes'], self.output.stat().st_size)
        self.assertEqual(case['output_to_source_ratio'], case['output_bytes'] / case['source_bytes'])
        self.assertGreaterEqual(case['seconds'], 0)

    def test_windows_report_requires_ordered_gdi_phases_and_a_job_identity(self):
        self.benchmark = Benchmark('microsoft-print-to-pdf', self.source)
        record = dict(job_id=7, port='PORTPROMPT:', start_doc_return_us=10,
                      first_page_draw_return_us=120, before_end_doc_us=150, end_doc_return_us=230)

        def submit(measurements=None):
            result = self.submit()
            if measurements is not None:
                result['gdi_submission'] = measurements
            return result

        with self.assertRaisesRegex(ValueError, 'Missing Windows GDI'):
            self.measure(submit)
        with self.assertRaisesRegex(ValueError, 'phase order'):
            self.measure(lambda: submit(dict(record, end_doc_return_us=29)))
        with self.assertRaisesRegex(ValueError, 'job identity'):
            self.measure(lambda: submit(dict(record, job_id=0)))
        self.assertEqual(self.benchmark.report['cases'], [])
        self.measure(lambda: submit(record))
        self.assertEqual(self.benchmark.report['cases'][0]['gdi_submission'], record)

    def test_validation_failure_never_records_a_success(self):
        def invalid(result):
            raise ValueError('Malformed or incomplete spooled PDF')
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            self.measure(validate=invalid)
        self.assertEqual(self.benchmark.report['cases'], [])

    def test_source_mutation_missing_output_wrong_pages_and_cancellation(self):
        def mutate():
            result = self.submit()
            self.source.write_bytes(b'changed source')
            return result
        with self.assertRaisesRegex(ValueError, 'changed its source'):
            self.measure(mutate)
        self.output.unlink()
        for result in (dict(status='cancelled', pages_drawn=[]),
                       dict(status='submitted', pages_drawn=[0])):
            with self.assertRaisesRegex(ValueError, 'requested pages'):
                self.measure(lambda: result)
        with self.assertRaises(FileNotFoundError):
            self.measure(lambda: dict(status='submitted', pages_drawn=[6]))
        self.assertEqual(self.benchmark.report['cases'], [])
        with self.assertRaisesRegex(ValueError, 'No completed'):
            self.benchmark.write(self.root / 'invalid.json')


class WindowsSpoolObservation(unittest.TestCase):
    def test_native_buffer_probe_reads_level_two_and_closes_the_queue(self):
        rows = []

        def enum_jobs(handle, first, limit, level, buffer, capacity, needed, returned):
            self.assertEqual((first, level), (0, 2))
            if buffer is None:
                self.assertEqual(capacity, 0)
                needed._obj.value = ctypes.sizeof(JobInfo2)
                return False
            row = JobInfo2.from_buffer(buffer)
            row.job_id, row.document, row.datatype = 7, 'Trial.pdf', 'RAW'
            row.status_mask, row.size = 8, 4096
            rows.append(row)
            returned._obj.value = 1
            return True

        api = SimpleNamespace(OpenPrinterW=Mock(return_value=True), ClosePrinter=Mock(return_value=True),
                              EnumJobsW=Mock(side_effect=enum_jobs))
        with patch.object(ctypes, 'WinDLL', return_value=api, create=True), \
             patch.object(ctypes, 'get_last_error', return_value=122, create=True), \
             closing(native_snapshots('Test printer', 'Trial.pdf', 1, .1)) as snapshots:
            self.assertEqual(next(snapshots), [Sample(7, 'RAW', 8, 4096)])
        self.assertEqual(api.EnumJobsW.call_count, 2)
        api.ClosePrinter.assert_called_once()

    def test_native_queue_buffer_limit_closes_the_queue(self):
        def enum_jobs(handle, first, limit, level, buffer, capacity, needed, returned):
            needed._obj.value = MAX_BUFFER_BYTES + 1
            return False

        api = SimpleNamespace(OpenPrinterW=Mock(return_value=True), ClosePrinter=Mock(return_value=True),
                              EnumJobsW=Mock(side_effect=enum_jobs))
        with patch.object(ctypes, 'WinDLL', return_value=api, create=True), \
             patch.object(ctypes, 'get_last_error', return_value=122, create=True), \
             self.assertRaisesRegex(ValueError, 'queue_buffer_limit'):
            next(native_snapshots('Test printer', 'Trial.pdf', 1, .1))
        api.ClosePrinter.assert_called_once()

    def test_only_the_exact_fixture_title_supplies_a_sample(self):
        rows = [SimpleNamespace(document=title, job_id=number, datatype='RAW', status_mask=8, size=number)
                for number, title in enumerate(('Private document.pdf', 'Trial ČŠŽ.pdf copy', 'Trial ČŠŽ.pdf'), 1)]
        self.assertEqual(matching_samples(rows, 'Trial ČŠŽ.pdf'), [Sample(3, 'RAW', 8, 3)])

    def test_preserves_peak_after_job_leaves_and_records_raw_status(self):
        snapshots = [[], [Sample(7, None, 8, 0)], [Sample(7, 'RAW', 16, 300)],
                     [Sample(7, 'RAW', 32, 200)], []]
        self.assertEqual(summarize(snapshots), dict(status='observed', job_id=7, datatype='RAW',
                         observed_status_mask=56, matching_samples=3, max_observed_spool_bytes=300))

    def test_missing_and_zero_size_are_not_measurements(self):
        self.assertEqual(summarize([[], []]), dict(status='unavailable', reason='job_not_observed'))
        observed = summarize([[Sample(7, 'RAW', 8, 0)], []])
        self.assertEqual(observed['status'], 'unavailable')
        self.assertEqual(observed['reason'], 'no_positive_spool_size')
        self.assertNotIn('max_observed_spool_bytes', observed)

    def test_ambiguous_titles_never_inherit_another_jobs_size(self):
        first = Sample(7, 'RAW', 8, 500)
        second = Sample(8, 'RAW', 8, 900)
        for snapshots in ([[first, second]], [[first], [], [second]]):
            with self.subTest(snapshots=snapshots):
                self.assertEqual(summarize(snapshots), dict(status='unavailable', reason='ambiguous_title'))


if __name__ == '__main__':
    unittest.main()
