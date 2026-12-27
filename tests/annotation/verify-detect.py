"""Independent stdlib consistency check; does not import the detector/converter.

Usage: python -I -B tests/annotation/verify-detect.py <actual-run-directory>
This checks accounting/transforms/source invariance, never detection accuracy.
"""
import hashlib
import json
from pathlib import Path
import sys


def valid_error(error):
    return (isinstance(error, dict) and isinstance(error.get('type'), str)
            and bool(error['type'].strip()) and isinstance(error.get('message'), str))


def check(directory):
    report = json.loads((directory / 'report.json').read_text(encoding='utf-8'))
    count = 0
    submissions = set()
    assert report['submission_performed'] is False
    assert report['quality_verified'] is False
    manifest = report['image_manifest']
    selected = manifest['images']
    records = report['images']
    assert isinstance(selected, list) and 1 <= len(selected) <= 200, 'invalid selected denominator'
    assert isinstance(records, list) and len(records) <= len(selected), 'unexpected image records'
    assert report['identity']['project_id'] == manifest['project_id'], 'project identity mismatch'
    assert len({image['image_id'] for image in selected}) == len(selected), 'duplicate selected image ID'
    assert len({str(Path(image['path']).resolve()).casefold() if sys.platform == 'win32'
                else str(Path(image['path']).resolve()) for image in selected}) == len(selected), 'duplicate selected path'
    weights = report['identity']['weights_sha256']
    assert (isinstance(weights, str) and len(weights) == 64
            and all(char in '0123456789abcdef' for char in weights)), 'invalid weights hash'
    source_label = 'local-detector:' + weights[:16]
    statuses = ('processed', 'processed_empty', 'processed_unmapped', 'unmapped', 'failed')
    counts = {status: 0 for status in statuses}
    counts['not_started'] = len(selected) - len(records)
    has_run_error = 'error' in report
    if has_run_error:
        assert valid_error(report['error']), 'invalid run error'
    assert not counts['not_started'] or has_run_error, 'missing records without explicit run error'
    for image, record in zip(selected, records):
        # The producer starts images in manifest order. Only an unstarted suffix
        # with a declared run error is allowed; skipped/reordered identities are not.
        for key in ('path', 'image_id', 'content_version', 'raw_width', 'raw_height'):
            assert type(record[key]) is type(image[key]) and record[key] == image[key], f'image identity mismatch: {key}'
        assert record['status'] in statuses, 'unknown image status'
        counts[record['status']] += 1
        if record['status'] == 'failed':
            assert valid_error(record.get('error')), 'failure without an error record'
            continue
        assert 'error' not in record, 'successful image has an error'
        raw = json.loads((directory / record['raw_file']).read_text(encoding='utf-8'))
        assert raw['image_id'] == record['image_id'], 'raw image identity mismatch'
        data = Path(record['path']).read_bytes()
        assert hashlib.sha256(data).hexdigest() == record['sha256'], 'source changed'
        framed = (10).to_bytes(8, 'little') + b'content-v1' + len(data).to_bytes(8, 'little') + data
        assert hashlib.sha256(framed).hexdigest() == record['content_version']
        assert raw['orig_shape'] == [record['raw_height'], record['raw_width']]
        assert len(raw['detections']) == record['raw_count']
        unknown = [n for n, d in enumerate(raw['detections']) if d['class_name'] not in report['categories']]
        assert unknown == record['unmapped_indices']
        expected = [d for d in raw['detections'] if d['class_name'] in report['categories']]
        actual = []
        for entry in record['batches']:
            batch = json.loads((directory / entry['path']).read_text(encoding='utf-8'))
            assert set(batch) == {'image_id', 'content_version', 'submission_id', 'operations'}
            assert batch['image_id'] == record['image_id']
            assert batch['content_version'] == record['content_version']
            assert batch['submission_id'] == entry['submission_id'] not in submissions
            submissions.add(batch['submission_id'])
            assert len(batch['operations']) == entry['operation_count'] <= 200
            assert (directory / entry['path']).stat().st_size <= 1048576
            actual.extend(batch['operations'])
        assert len(expected) == len(actual) == record['mapped_count'], 'silent lost proposal'
        for detection, operation in zip(expected, actual):
            left, top, right, bottom = detection['xyxy']
            assert operation['bbox'] == [left, top, right - left, bottom - top]
            assert operation['category_id'] == report['categories'][detection['class_name']]
            assert operation['origin']['model_score'] == detection['score']
            assert operation['origin']['source_label'] == source_label, 'weights/source label mismatch'
            assert operation['op'] == 'create'
        expected_status = ('processed_empty' if not raw['detections'] else
                           'unmapped' if not expected else
                           'processed_unmapped' if unknown else 'processed')
        assert record['status'] == expected_status, 'image status mismatch'
        if expected_status == 'processed_empty':
            assert len(record['batches']) == 1, 'empty result requires one explicit empty batch'
        if expected_status == 'unmapped':
            assert not record['batches'], 'unmapped result cannot declare empty work'
        count += len(actual)
    assert (isinstance(report['counts'], dict) and set(report['counts']) == set(counts)
            and all(type(value) is int and value >= 0 for value in report['counts'].values())), 'invalid status counts'
    assert report['counts'] == counts, 'status count mismatch'
    expected_status = ('failed' if has_run_error else 'needs_attention' if any(
        counts[status] for status in ('failed', 'unmapped', 'processed_unmapped')) else 'processed')
    assert report['status'] == expected_status, 'overall status mismatch'
    summary = ', '.join(f'{status}={value}' for status, value in counts.items())
    print(f'Independent detect consistency PASS: selected={len(selected)}, records={len(records)}, '
          f'status={expected_status}, {summary}, {count} mapped proposals; not accuracy')


if __name__ == '__main__':
    check(Path(sys.argv[1]))
