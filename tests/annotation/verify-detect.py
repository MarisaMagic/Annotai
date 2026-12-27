"""Independent stdlib consistency check; does not import the detector/converter.

Usage: python -I -B tests/annotation/verify-detect.py <actual-run-directory>
This checks accounting/transforms/source invariance, never detection accuracy.
"""
import hashlib
import json
from pathlib import Path
import sys


def check(directory):
    report = json.loads((directory / 'report.json').read_text(encoding='utf-8'))
    count = 0
    submissions = set()
    assert report['submission_performed'] is False
    assert report['quality_verified'] is False
    for record in report['images']:
        if record['status'] == 'failed':
            assert record.get('error'), 'failure without an error record'
            continue
        raw = json.loads((directory / record['raw_file']).read_text(encoding='utf-8'))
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
            assert operation['op'] == 'create'
        if unknown:
            assert record['status'] in ('unmapped', 'processed_unmapped')
        if not raw['detections']:
            assert record['status'] == 'processed_empty' and len(record['batches']) == 1
        count += len(actual)
    print(f'Independent detect consistency PASS: {len(report["images"])} images, {count} mapped proposals; not accuracy')


if __name__ == '__main__':
    check(Path(sys.argv[1]))
