"""Opt-in local YOLO detection -> raw evidence + explicit core FileBatch files.

No core writes, installs, downloads, model selection, reference labels or matching.
Run with the explicitly authorized interpreter using -I -B. See the example guide.
"""
import argparse
from datetime import datetime, timezone
import hashlib
from importlib import metadata
import io
import json
import math
import os
from pathlib import Path
import re
import socket
import sys
import time


def parse_json(text):
    def pairs(items):
        result = {}
        for key, value in items:
            if key in result:
                raise ValueError('duplicate_json_key')
            result[key] = value
        return result

    def constant(_):
        raise ValueError('nonfinite_json')

    def number(value):
        result = float(value)
        if not math.isfinite(result):
            raise ValueError('nonfinite_json')
        return result

    return json.loads(text, object_pairs_hook=pairs, parse_constant=constant, parse_float=number)


def encoded(value):
    return json.dumps(value, ensure_ascii=False, allow_nan=False, sort_keys=True,
                      separators=(',', ':')).encode('utf-8')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def content_token(data):
    return sha(b''.join(len(part).to_bytes(8, 'little') + part
                        for part in (b'content-v1', data)))


def identifier(value, length):
    return isinstance(value, str) and re.fullmatch('[0-9a-f]{%d}' % length, value) is not None


def label(value):
    return (isinstance(value, str) and bool(value.strip())
            and len(value.encode('utf-8')) <= 256
            and not any(ord(char) < 32 or ord(char) == 127 for char in value))


def validate_manifest(value):
    if (not isinstance(value, dict) or set(value) != {'project_id', 'images'}
            or not identifier(value['project_id'], 32)
            or not isinstance(value['images'], list) or not 1 <= len(value['images']) <= 200):
        raise ValueError('invalid_image_manifest')
    ids, paths = set(), set()
    for image in value['images']:
        if (not isinstance(image, dict) or set(image) != {
                'path', 'image_id', 'content_version', 'raw_width', 'raw_height'}
                or not identifier(image['image_id'], 64)
                or not identifier(image['content_version'], 64)
                or not all(type(image[key]) is int and 0 < image[key] <= 32768
                           for key in ('raw_width', 'raw_height'))
                or not isinstance(image['path'], str)):
            raise ValueError('invalid_image_entry')
        source = Path(image['path'])
        if not source.is_absolute() or not source.is_file():
            raise ValueError('source_must_be_explicit_local_file')
        canonical = os.path.normcase(str(source.resolve()))
        if image['image_id'] in ids or canonical in paths:
            raise ValueError('duplicate_image')
        ids.add(image['image_id'])
        paths.add(canonical)
    return value


def convert(raw, categories, width, height, source_label):
    operations, unmapped = [], []
    for index, row in enumerate(raw):
        coords = row['xyxy']
        score = row['score']
        class_id = row['class_id']
        if (type(class_id) is not int or class_id < 0 or not label(row['class_name'])
                or type(score) not in (float, int) or not math.isfinite(score) or not 0 <= score <= 1
                or not isinstance(coords, list) or len(coords) != 4
                or any(type(n) not in (float, int) or not math.isfinite(n) for n in coords)):
            raise ValueError('invalid_model_detection')
        x1, y1, x2, y2 = coords
        if not (0 <= x1 < x2 <= width and 0 <= y1 < y2 <= height):
            raise ValueError('invalid_model_geometry')
        if row['class_name'] not in categories:
            unmapped.append(index)
            continue
        operations.append({'op': 'create', 'category_id': categories[row['class_name']],
                           'bbox': [x1, y1, x2-x1, y2-y1],
                           'origin': {'source_label': source_label, 'model_score': score}})
    return operations, unmapped


def batches(operations, image_id, token, identity):
    chunks = [operations[n:n+200] for n in range(0, len(operations), 200)] or [[]]
    # Full proposal is part of identity; changing any chunk cannot reuse other IDs.
    digest = sha(encoded({'identity': identity, 'image_id': image_id,
                          'content_version': token, 'operations': operations}))
    return [{'submission_id': 'detect:' + sha(encoded([digest, index])),
             'image_id': image_id, 'content_version': token, 'operations': chunk}
            for index, chunk in enumerate(chunks)]


def write_json(path, value):
    data = encoded(value)
    with path.open('xb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def local_file(value, suffix=None):
    path = Path(value)
    if not path.is_file() or (suffix is not None and path.suffix.lower() != suffix):
        raise ValueError('required_local_file_missing_or_wrong_type')
    return path.resolve()


def offline_runtime(output):
    # Defense in depth for this child, NOT a hostile-code/OS network sandbox.
    for key, child in [('YOLO_CONFIG_DIR', 'yolo'), ('MPLCONFIGDIR', 'mpl'),
                       ('TORCH_HOME', 'torch'), ('HF_HOME', 'hf')]:
        path = output / 'cache' / child
        path.mkdir(parents=True)
        os.environ[key] = str(path)
    os.environ['YOLO_AUTOINSTALL'] = 'false'
    os.environ['YOLO_OFFLINE'] = 'true'
    sys.dont_write_bytecode = True

    def refused(*_args, **_kwargs):
        raise PermissionError('network_disabled_for_local_example')

    socket.socket.connect = refused
    socket.socket.connect_ex = refused
    socket.create_connection = refused


def infer(args, output, manifest, categories, identity, report):
    offline_runtime(output)
    from PIL import Image
    from ultralytics import YOLO, settings

    settings.update({'sync': False})
    model = YOLO(str(args.weights), task='detect')
    names = model.names
    report['model_classes'] = names
    unknown = set(categories) - set(names.values())
    if unknown:
        raise ValueError('mapping_names_not_in_model:' + ','.join(sorted(unknown)))
    if sha(args.weights.read_bytes()) != identity['weights_sha256']:
        raise ValueError('weights_changed')
    source_label = 'local-detector:' + identity['weights_sha256'][:16]
    for ordinal, image in enumerate(manifest['images']):
        started = time.perf_counter()
        record = {**image, 'status': 'failed', 'raw_count': None, 'mapped_count': 0,
                  'unmapped_indices': [], 'batches': []}
        report['images'].append(record)
        try:
            path = Path(image['path'])
            if path.stat().st_size > 33554432:
                raise ValueError('source_too_large')
            data = path.read_bytes()
            record['sha256'] = sha(data)
            if content_token(data) != image['content_version']:
                raise ValueError('source_version_conflict')
            with Image.open(io.BytesIO(data)) as decoded:
                if decoded.format not in ('JPEG', 'PNG'):
                    raise ValueError('unsupported_format')
                if decoded.getexif().get(274, 1) != 1:
                    raise ValueError('orientation_transform_unavailable')
                if decoded.size != (image['raw_width'], image['raw_height']):
                    raise ValueError('source_dimensions_mismatch')
                if decoded.width * decoded.height * 4 > 134217728:
                    raise ValueError('decode_limit')
                decoded.load()
                pixels = decoded.convert('RGB')
            pixels.info.clear()  # No auto orientation in the model input adapter.
            results = model.predict(source=pixels, **identity['parameters'])
            result, = results
            if tuple(result.orig_shape) != (image['raw_height'], image['raw_width']):
                raise ValueError('model_dimensions_mismatch')
            xyxy = result.boxes.xyxy.cpu().tolist()
            scores = result.boxes.conf.cpu().tolist()
            classes = result.boxes.cls.cpu().tolist()
            if not len(xyxy) == len(scores) == len(classes):
                raise ValueError('model_array_length_mismatch')
            raw = []
            for box, score, class_id in zip(xyxy, scores, classes):
                if not math.isfinite(class_id) or class_id != int(class_id):
                    raise ValueError('invalid_model_class')
                raw.append({'class_id': int(class_id), 'class_name': result.names[int(class_id)],
                            'score': score, 'xyxy': box})
            record['raw_count'] = len(raw)
            raw_name = f'image-{ordinal:03d}.raw.json'
            write_json(output / raw_name, {'image_id': image['image_id'],
                       'orig_shape': list(result.orig_shape), 'detections': raw,
                       'speed_ms': result.speed})
            record['raw_file'] = raw_name
            operations, unmapped = convert(raw, categories, image['raw_width'],
                                          image['raw_height'], source_label)
            record['mapped_count'] = len(operations)
            record['unmapped_indices'] = unmapped
            if len(raw) >= args.max_det:
                raise ValueError('detection_limit_reached_no_submission')
            if sha(path.read_bytes()) != record['sha256']:
                raise ValueError('source_changed_during_inference')
            # Unknown-only output is unresolved, never a successful empty negative.
            if raw and not operations:
                record['status'] = 'unmapped'
                continue
            files = batches(operations, image['image_id'], image['content_version'],
                            {**identity, 'image_sha256': record['sha256']})
            for chunk, batch in enumerate(files):
                if len(encoded(batch)) > 1048576:
                    raise ValueError('batch_file_too_large')
                name = f'image-{ordinal:03d}.batch-{chunk:03d}.json'
                write_json(output / name, batch)
                record['batches'].append({'path': name, 'submission_id': batch['submission_id'],
                                          'operation_count': len(batch['operations'])})
            record['status'] = ('processed_unmapped' if unmapped else
                                'processed' if raw else 'processed_empty')
        except Exception as error:
            record['error'] = {'type': type(error).__name__, 'message': str(error)}
            record['status'] = 'failed'
        finally:
            record['duration_seconds'] = time.perf_counter() - started


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ('weights', 'interpreter', 'images', 'categories', 'model-source', 'output', 'device', 'run-id'):
        parser.add_argument('--' + flag, required=True)
    parser.add_argument('--imgsz', type=int, default=1280)
    parser.add_argument('--conf', type=float, default=0.25)
    parser.add_argument('--iou', type=float, default=0.7)
    parser.add_argument('--max-det', type=int, default=10000)
    args = parser.parse_args(argv)
    try:
        output = Path(args.output).resolve()
        if output.exists():
            raise ValueError('output_exists')
        if not output.parent.is_dir():
            raise ValueError('output_parent_missing')
        if not Path(args.interpreter).samefile(sys.executable):
            raise ValueError('interpreter_mismatch')
        if (not label(args.run_id) or not label(args.device)
                or not 32 <= args.imgsz <= 4096 or args.imgsz % 32
                or not math.isfinite(args.conf) or not 0 < args.conf <= 1
                or not math.isfinite(args.iou) or not 0 < args.iou <= 1
                or not 201 <= args.max_det <= 30000):
            raise ValueError('invalid_parameters')
        args.weights = local_file(args.weights, '.pt')
        image_path = local_file(args.images, '.json')
        category_path = local_file(args.categories, '.json')
        source_path = local_file(args.model_source, '.json')
        manifest_bytes, category_bytes = image_path.read_bytes(), category_path.read_bytes()
        source_bytes = source_path.read_bytes()
        manifest = validate_manifest(parse_json(manifest_bytes.decode('utf-8-sig')))
        categories = parse_json(category_bytes.decode('utf-8-sig'))
        if (not isinstance(categories, dict) or not categories
                or not all(label(k) and identifier(v, 32) for k, v in categories.items())):
            raise ValueError('invalid_category_mapping')
        model_source = parse_json(source_bytes.decode('utf-8-sig'))
        weight_hash = sha(args.weights.read_bytes())
        if (not isinstance(model_source, dict)
                or str(model_source.get('sha256', '')).lower() != weight_hash
                or not all(label(model_source.get(k)) for k in ('source', 'license_notice'))):
            raise ValueError('model_source_hash_or_license_missing')
        parameters = {'device': args.device, 'imgsz': args.imgsz, 'conf': args.conf,
                      'iou': args.iou, 'max_det': args.max_det, 'save': False,
                      'verbose': False, 'augment': False, 'rect': True}
        identity = {'run_id': args.run_id, 'weights_sha256': weight_hash,
                    'script_sha256': sha(Path(__file__).read_bytes()),
                    'manifest_sha256': sha(manifest_bytes), 'categories_sha256': sha(category_bytes),
                    'model_source_sha256': sha(source_bytes), 'project_id': manifest['project_id'],
                    'interpreter': str(Path(sys.executable).resolve()),
                    'python': sys.version, 'packages': {name: metadata.version(name) for name in
                    ('torch', 'ultralytics', 'Pillow', 'opencv-python', 'numpy')},
                    'parameters': parameters}
        output.mkdir()  # Atomic reservation; never reuse an existing/partial directory.
    except (ValueError, OSError, metadata.PackageNotFoundError) as error:
        print(f'preflight_error: {error}', file=sys.stderr)
        return 2
    started = time.perf_counter()
    report = {'schema_version': 1, 'created_utc': datetime.now(timezone.utc).isoformat(),
              'identity': identity, 'weights_path': str(args.weights), 'model_source': model_source,
              'image_manifest': manifest, 'categories': categories, 'images': [],
              'submission_performed': False, 'quality_verified': False,
              'status': 'failed', 'argv': sys.argv[1:]}
    try:
        infer(args, output, manifest, categories, identity, report)
        report['status'] = ('needs_attention' if any(i['status'] in
                            ('failed', 'unmapped', 'processed_unmapped') for i in report['images'])
                            else 'processed')
    except Exception as error:
        report['error'] = {'type': type(error).__name__, 'message': str(error)}
    report['duration_seconds'] = time.perf_counter() - started
    report['counts'] = {status: sum(i['status'] == status for i in report['images']) for status in
                        ('processed', 'processed_empty', 'processed_unmapped', 'unmapped', 'failed')}
    report['counts']['not_started'] = len(manifest['images']) - len(report['images'])
    write_json(output / 'report.json', report)
    print(json.dumps({'output': str(output), 'status': report['status'], 'counts': report['counts']}))
    return 0 if report['status'] == 'processed' else 1


if __name__ == '__main__':
    sys.exit(main())
