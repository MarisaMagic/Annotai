"""Independent checker regressions: tiny authored fixtures, not model proof."""
import contextlib
import copy
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
CHECKER = ROOT / 'tests/annotation/verify-detect.py'


class Checker(unittest.TestCase):
    def setUp(self):
        parent = ROOT / '.runtime/temp'
        parent.mkdir(parents=True, exist_ok=True)
        self.temp = tempfile.TemporaryDirectory(dir=parent)
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        spec = importlib.util.spec_from_file_location('verify_detect', CHECKER)
        self.checker = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.checker)
        self.report = {'image_manifest': {'project_id': 'a' * 32, 'images': []},
                       'identity': {'project_id': 'a' * 32, 'weights_sha256': '1234567890abcdef' * 4},
                       'images': [], 'categories': {'car': 'd' * 32},
                       'submission_performed': False, 'quality_verified': False,
                       'status': 'processed', 'counts': {key: 0 for key in
                       ('processed', 'processed_empty', 'processed_unmapped', 'unmapped', 'failed', 'not_started')}}
        for index in range(2):
            data = f'authored consistency fixture {index}; not an image or inference'.encode()
            source = self.directory / f'source-{index}.jpg'
            source.write_bytes(data)
            framed = (10).to_bytes(8, 'little') + b'content-v1' + len(data).to_bytes(8, 'little') + data
            image = {'path': str(source), 'image_id': str(index + 1) * 64,
                     'content_version': hashlib.sha256(framed).hexdigest(),
                     'raw_width': 100, 'raw_height': 50}
            self.report['image_manifest']['images'].append(image)
            raw_name, batch_name = f'raw-{index}.json', f'batch-{index}.json'
            self.write(raw_name, {'image_id': image['image_id'], 'orig_shape': [50, 100],
                                 'detections': [{'class_id': 2, 'class_name': 'car',
                                 'xyxy': [4, 6, 14, 26], 'score': .7}]})
            self.write(batch_name, {'image_id': image['image_id'], 'content_version': image['content_version'],
                                   'submission_id': f'authored-{index}', 'operations': [
                                   {'op': 'create', 'category_id': 'd' * 32, 'bbox': [4, 6, 10, 20],
                                    'origin': {'source_label': 'local-detector:1234567890abcdef', 'model_score': .7}}]})
            self.report['images'].append({**image, 'status': 'processed', 'raw_count': 1,
                'mapped_count': 1, 'unmapped_indices': [], 'sha256': hashlib.sha256(data).hexdigest(),
                'raw_file': raw_name, 'batches': [{'path': batch_name, 'submission_id': f'authored-{index}',
                                               'operation_count': 1}]})
        self.report['counts']['processed'] = 2

    def write(self, name, value):
        (self.directory / name).write_text(json.dumps(value), encoding='utf-8')

    def verify(self):
        self.write('report.json', self.report)
        with contextlib.redirect_stdout(io.StringIO()) as output:
            self.checker.check(self.directory)
        return output.getvalue()

    def rejects(self):
        with self.assertRaises(AssertionError):
            self.verify()

    def test_complete_ordered_manifest_is_consistent_not_quality(self):
        self.assertIn('not accuracy', self.verify())

    def test_missing_second_record_cannot_shrink_denominator(self):
        self.report['images'].pop()
        self.rejects()

    def test_missing_all_records_cannot_pass_zero_images(self):
        self.report['images'].clear()
        self.rejects()

    def test_extra_record_cannot_expand_selected_denominator(self):
        self.report['images'].append(copy.deepcopy(self.report['images'][0]))
        self.rejects()

    def test_unstarted_declaration_cannot_hide_skipped_first_image(self):
        self.report['images'].pop(0)
        self.report['counts'].update(processed=1, not_started=1)
        self.report['status'] = 'failed'
        self.report['error'] = {'type': 'RuntimeError', 'message': 'interrupted'}
        self.rejects()

    def test_duplicate_record_refused_even_with_distinct_submission(self):
        self.report['images'][1] = copy.deepcopy(self.report['images'][0])
        self.report['images'][1]['batches'] = []
        # Keep duplicate a consistency-valid failed record to isolate identity checks.
        self.report['images'][1].update(status='failed', error={'type': 'OSError', 'message': 'read failed'})
        self.report['counts'].update(processed=1, failed=1)
        self.report['status'] = 'needs_attention'
        self.rejects()

    def test_unexpected_record_id_refused_before_raw_linkage(self):
        self.report['images'][1].update(image_id='f' * 64, status='failed',
                                       error={'type': 'OSError', 'message': 'read failed'})
        self.report['counts'].update(processed=1, failed=1)
        self.report['status'] = 'needs_attention'
        self.rejects()

    def test_out_of_order_records_refused(self):
        self.report['images'].reverse()
        self.rejects()

    def test_manifest_identity_fields_must_match_each_record(self):
        original = copy.deepcopy(self.report)
        for key, changed in [('path', 'other.jpg'), ('image_id', 'e' * 64),
                             ('content_version', 'f' * 64), ('raw_width', 99), ('raw_height', 49)]:
            with self.subTest(key=key):
                self.report = copy.deepcopy(original)
                self.report['image_manifest']['images'][1][key] = changed
                self.rejects()

    def test_duplicate_manifest_id_or_path_refused(self):
        original = copy.deepcopy(self.report)
        for key in ('image_id', 'path'):
            with self.subTest(key=key):
                self.report = copy.deepcopy(original)
                value = self.report['image_manifest']['images'][0][key]
                self.report['image_manifest']['images'][1][key] = value
                self.report['images'][1][key] = value
                self.report['images'][1].update(status='failed', error={'type': 'OSError', 'message': 'failed'})
                self.report['counts'].update(processed=1, failed=1)
                self.report['status'] = 'needs_attention'
                self.rejects()

    def test_project_identity_must_match_manifest(self):
        self.report['identity']['project_id'] = 'b' * 32
        self.rejects()

    def test_counts_recomputed_including_not_started(self):
        original = copy.deepcopy(self.report)
        for key in self.report['counts']:
            with self.subTest(key=key):
                self.report = copy.deepcopy(original)
                self.report['counts'][key] += 1
                self.rejects()

    def test_count_keys_and_integer_types_must_be_exact(self):
        original = self.report['counts'].copy()
        for counts in [{**original, 'unexpected': 0},
                       {k: v for k, v in original.items() if k != 'failed'},
                       {**original, 'not_started': False}]:
            with self.subTest(counts=counts):
                self.report['counts'] = counts
                self.rejects()

    def test_unknown_or_inconsistent_record_status_refused(self):
        for status in ('unrecognized', 'processed_empty', 'processed_unmapped', 'unmapped'):
            with self.subTest(status=status):
                self.report['images'][0]['status'] = status
                self.report['counts'] = {key: 0 for key in self.report['counts']}
                self.report['counts'].update(processed=1)
                if status in self.report['counts']:
                    self.report['counts'][status] += 1
                self.report['status'] = 'needs_attention' if 'unmapped' in status else 'processed'
                self.rejects()

    def test_overall_status_must_match_recomputed_counts_and_error(self):
        for status in ('failed', 'needs_attention', 'unknown'):
            with self.subTest(status=status):
                self.report['status'] = status
                self.rejects()

    def test_honest_failed_record_preserves_full_selected_denominator(self):
        self.report['images'][1].update(status='failed', error={'type': 'OSError', 'message': 'failed'})
        self.report['counts'].update(processed=1, failed=1)
        self.report['status'] = 'needs_attention'
        output = self.verify()
        self.assertIn('selected=2', output)
        self.assertIn('failed=1', output)

    def test_honest_unstarted_suffix_requires_report_error_and_failed_overall(self):
        self.report['images'].pop()
        self.report['counts'].update(processed=1, not_started=1)
        self.report['status'] = 'failed'
        self.report['error'] = {'type': 'RuntimeError', 'message': 'run interrupted before second image'}
        output = self.verify()
        self.assertIn('selected=2', output)
        self.assertIn('not_started=1', output)

    def test_honest_no_started_images_with_report_error_is_not_empty_success(self):
        self.report['images'].clear()
        self.report['counts'].update(processed=0, not_started=2)
        self.report['status'] = 'failed'
        self.report['error'] = {'type': 'RuntimeError', 'message': 'model load failed'}
        self.assertIn('not_started=2', self.verify())

    def test_declared_not_started_without_run_error_refused(self):
        self.report['images'].pop()
        self.report['counts'].update(processed=1, not_started=1)
        self.report['status'] = 'failed'
        self.rejects()

    def test_run_error_requires_failed_overall_status(self):
        self.report['error'] = {'type': 'RuntimeError', 'message': 'finalization failed'}
        self.rejects()

    def test_failed_record_requires_structured_nonempty_error(self):
        self.report['images'][0]['status'] = 'failed'
        self.report['counts'].update(processed=1, failed=1)
        self.report['status'] = 'needs_attention'
        for error in (None, {}, 'failed', {'type': '', 'message': 'x'}):
            with self.subTest(error=error):
                self.report['images'][0]['error'] = error
                self.rejects()

    def test_raw_image_identity_must_match_manifest_and_record(self):
        raw = json.loads((self.directory / 'raw-0.json').read_text())
        raw['image_id'] = 'e' * 64
        self.write('raw-0.json', raw)
        self.rejects()

    def test_source_label_must_link_to_weights_hash(self):
        batch = json.loads((self.directory / 'batch-0.json').read_text())
        batch['operations'][0]['origin']['source_label'] = 'local-detector:ffffffffffffffff'
        self.write('batch-0.json', batch)
        self.rejects()

    def test_changed_weights_identity_refuses_original_source_label(self):
        self.report['identity']['weights_sha256'] = 'f' * 64
        self.rejects()

    def test_empty_selected_manifest_is_not_a_zero_image_pass(self):
        self.report['image_manifest']['images'].clear()
        self.report['images'].clear()
        self.report['counts']['processed'] = 0
        self.rejects()

    def test_actual_checker_cli_reports_full_coverage(self):
        self.write('report.json', self.report)
        process = subprocess.run([sys.executable, '-I', '-B', str(CHECKER), str(self.directory)],
                                 capture_output=True, text=True, timeout=20)
        self.assertEqual(process.returncode, 0, process.stderr)
        self.assertIn('selected=2', process.stdout)
        self.assertIn('not accuracy', process.stdout)

    def test_helper_command_works_in_fresh_owned_checkout_without_runtime(self):
        sandbox = self.directory / 'fresh'
        (sandbox / 'annotation/examples').mkdir(parents=True)
        (sandbox / 'tests/annotation').mkdir(parents=True)
        for relative in ('annotation/examples/detect.py', 'tests/annotation/detect_test.py'):
            shutil.copyfile(ROOT / relative, sandbox / relative)
        self.assertFalse((sandbox / '.runtime').exists())
        process = subprocess.run([sys.executable, '-I', '-B', str(sandbox / 'tests/annotation/detect_test.py')],
                                 cwd=sandbox, capture_output=True, text=True, timeout=30)
        self.assertEqual(process.returncode, 0, process.stderr)
        self.assertIn('Ran 11 tests', process.stderr)


if __name__ == '__main__':
    unittest.main(verbosity=2)
