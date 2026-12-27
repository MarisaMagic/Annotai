"""Standard-library tests. No torch/model import; real inference is separate evidence."""
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'annotation/examples/detect.py'


def module():
    spec = importlib.util.spec_from_file_location('annotai_detect', SCRIPT)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


class OwnedTempCase(unittest.TestCase):
    def setUp(self):
        (ROOT / '.runtime/temp').mkdir(parents=True, exist_ok=True)


class Helpers(OwnedTempCase):
    def setUp(self):
        super().setUp()
        self.detect = module()

    def test_strict_json_rejects_duplicates_and_nonfinite(self):
        for value in ['{"x":1,"x":2}', '{"x":NaN}', '{"x":Infinity}', '{"x":1e999}']:
            with self.assertRaises(ValueError):
                self.detect.parse_json(value)

    def test_token_matches_literal_core_framing(self):
        data = b'original bytes'
        expected = hashlib.sha256((10).to_bytes(8, 'little') + b'content-v1'
                                  + len(data).to_bytes(8, 'little') + data).hexdigest()
        self.assertEqual(self.detect.content_token(data), expected)

    def test_mapping_is_explicit_and_unknowns_are_not_forced(self):
        raw = [{'class_id': 2, 'class_name': 'car', 'score': .7, 'xyxy': [4, 6, 14, 26]},
               {'class_id': 9, 'class_name': 'traffic light', 'score': .8, 'xyxy': [1, 2, 3, 4]}]
        operations, unmapped = self.detect.convert(raw, {'car': 'a' * 32}, 100, 50, 'label')
        self.assertEqual(operations, [{'op': 'create', 'category_id': 'a' * 32,
                                      'bbox': [4, 6, 10, 20],
                                      'origin': {'source_label': 'label', 'model_score': .7}}])
        self.assertEqual(unmapped, [1])

    def test_invalid_geometry_score_class_never_emits_partial(self):
        for field, value in [('xyxy', [0, 0, float('nan'), 1]), ('xyxy', [0, 0, 101, 1]),
                             ('xyxy', [1, 1, 1, 2]), ('score', float('inf')),
                             ('score', -.1), ('class_id', 2.5)]:
            row = {'class_id': 2, 'class_name': 'car', 'score': .7, 'xyxy': [1, 1, 2, 2]}
            row[field] = value
            with self.assertRaises(ValueError):
                self.detect.convert([row], {'car': 'a' * 32}, 100, 50, 'label')

    def test_batches_chunk_401_without_loss_and_have_exact_file_shape(self):
        operations = [{'op': 'create', 'category_id': 'a' * 32, 'bbox': [n, 1, 1, 1]}
                      for n in range(401)]
        batches = self.detect.batches(operations, 'b' * 64, 'c' * 64, {'run_id': 'first'})
        self.assertEqual([len(x['operations']) for x in batches], [200, 200, 1])
        self.assertEqual([op for b in batches for op in b['operations']], operations)
        self.assertEqual(len({b['submission_id'] for b in batches}), 3)
        self.assertEqual(set(batches[0]), {'submission_id', 'image_id', 'content_version', 'operations'})
        self.assertEqual(batches, self.detect.batches(operations, 'b' * 64, 'c' * 64, {'run_id': 'first'}))
        for identity in [{'run_id': 'next'}, {'run_id': 'first', 'weights_sha256': 'other'}]:
            self.assertNotEqual(batches[0]['submission_id'], self.detect.batches(
                operations, 'b' * 64, 'c' * 64, identity)[0]['submission_id'])
        self.assertEqual(len(self.detect.batches([], 'b' * 64, 'c' * 64, {})), 1)

    def test_manifest_requires_unique_ready_raw_identities(self):
        with tempfile.TemporaryDirectory(dir=ROOT / '.runtime/temp') as temp:
            source = Path(temp) / 'source.jpg'
            source.write_bytes(b'source')
            row = {'path': str(source), 'image_id': 'b' * 64, 'content_version': 'c' * 64,
                   'raw_width': 100, 'raw_height': 50}
            good = {'project_id': 'a' * 32, 'images': [row]}
            self.assertEqual(self.detect.validate_manifest(good)['images'][0]['raw_width'], 100)
            for bad in [{**good, 'images': [row, row]},
                        {**good, 'images': [{**row, 'raw_width': True}]},
                        {**good, 'images': [{**row, 'content_version': None}]},
                        {**good, 'images': [{**row, 'path': 'https://example.com/a.jpg'}]}]:
                with self.assertRaises(ValueError):
                    self.detect.validate_manifest(bad)


class Cli(OwnedTempCase):
    def run_cli(self, *args):
        return subprocess.run([sys.executable, '-I', '-B', str(SCRIPT), *args],
                              capture_output=True, text=True, timeout=20)

    def test_help_has_explicit_inputs_without_loading_model(self):
        process = self.run_cli('--help')
        self.assertEqual(process.returncode, 0, process.stderr)
        for flag in ['--weights', '--interpreter', '--images', '--categories', '--output', '--device', '--run-id']:
            self.assertIn(flag, process.stdout)

    def test_cli_no_clobber_before_model_import(self):
        with tempfile.TemporaryDirectory(dir=ROOT / '.runtime/temp') as temp:
            dest = Path(temp)
            marker = dest / 'marker'
            marker.write_bytes(b'keep')
            result = self.run_cli('--weights', 'missing.pt', '--interpreter', sys.executable,
                                  '--images', 'missing.json', '--categories', 'missing.json',
                                  '--model-source', 'missing.json', '--output', str(dest),
                                  '--device', 'cpu', '--run-id', 'test')
            self.assertEqual(result.returncode, 2)
            self.assertIn('output_exists', result.stderr)
            self.assertEqual(marker.read_bytes(), b'keep')

    def test_cli_missing_inputs_is_nonzero_not_processed_empty(self):
        result = self.run_cli()
        self.assertEqual(result.returncode, 2)
        self.assertIn('required', result.stderr)

    def test_invalid_parameters_missing_weights_and_interpreter_fail_before_inference(self):
        with tempfile.TemporaryDirectory(dir=ROOT / '.runtime/temp') as temp:
            base = ['--weights', str(Path(temp) / 'absent.pt'), '--interpreter', sys.executable,
                    '--images', 'missing.json', '--categories', 'missing.json',
                    '--model-source', 'missing.json', '--output', str(Path(temp) / 'new'),
                    '--device', 'cpu', '--run-id', 'test']
            for extra, expected in [([], 'required_local_file_missing'),
                                    (['--conf', 'nan'], 'invalid_parameters'),
                                    (['--max-det', '200'], 'invalid_parameters'),
                                    (['--imgsz', '33'], 'invalid_parameters'),
                                    (['--interpreter', str(SCRIPT)], 'interpreter_mismatch')]:
                process = self.run_cli(*(base + extra))
                self.assertEqual(process.returncode, 2, process.stderr)
                self.assertIn(expected, process.stderr)
                self.assertFalse((Path(temp) / 'new').exists())

    def test_cli_rejects_invalid_manifest_mapping_and_provenance_without_heavy_import(self):
        with tempfile.TemporaryDirectory(dir=ROOT / '.runtime/temp') as temp:
            parent = Path(temp)
            weights, source, images, categories, license_file = [parent / name for name in
                ('local.pt', 'source.jpg', 'images.json', 'categories.json', 'SOURCE.json')]
            weights.write_bytes(b'not a model; must never be loaded by these preflight cases')
            source.write_bytes(b'original')
            valid = {'project_id': 'a' * 32, 'images': [{'path': str(source), 'image_id': 'b' * 64,
                     'content_version': 'c' * 64, 'raw_width': 100, 'raw_height': 50}]}
            args = ['--weights', str(weights), '--interpreter', sys.executable,
                    '--images', str(images), '--categories', str(categories),
                    '--model-source', str(license_file), '--output', str(parent / 'new'),
                    '--device', 'cpu', '--run-id', 'test']
            for manifest, mapping, model_source, expected in [
                    ({'project_id': 'a' * 32, 'images': []}, {'car': 'd' * 32}, {}, 'invalid_image_manifest'),
                    (valid, {'car': 'not-an-id'}, {}, 'invalid_category_mapping'),
                    (valid, {'car': 'd' * 32}, {'sha256': '0' * 64}, 'model_source_hash_or_license_missing')]:
                images.write_text(json.dumps(manifest), encoding='utf-8')
                categories.write_text(json.dumps(mapping), encoding='utf-8')
                license_file.write_text(json.dumps(model_source), encoding='utf-8')
                process = self.run_cli(*args)
                self.assertEqual(process.returncode, 2, process.stderr)
                self.assertIn(expected, process.stderr)
                self.assertFalse((parent / 'new').exists())


if __name__ == '__main__':
    unittest.main(verbosity=2)
