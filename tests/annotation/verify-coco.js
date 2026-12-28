// Independent output oracle: literal expectations, no production code imports.
// Usage: privateBun tests/annotation/verify-coco.js <export-dir> <literal-expectations.json>
const [directory, expectedPath] = Bun.argv.slice(2);
if (!directory || !expectedPath) throw new Error("Expected export directory and literal expectations JSON");
const actual = await Bun.file(`${directory}/annotations.json`).json();
const manifest = await Bun.file(`${directory}/manifest.json`).json();
const expected = await Bun.file(expectedPath).json();
function check(condition, message) { if (!condition) throw new Error(message); }
function equal(actual, expected, label) {
  check(JSON.stringify(actual) === JSON.stringify(expected), `${label}: actual=${JSON.stringify(actual)} expected=${JSON.stringify(expected)}`);
}
check(manifest.format === "annotai-coco-detection-v1", "manifest format");
equal(manifest.revision, expected.revision, "snapshot revision");
equal(manifest.selected, expected.selected, "selected denominator");
equal(manifest.exported, expected.images.length, "coverage");
equal(manifest.failed, expected.failed, "failure count");
equal(manifest.unprocessed, expected.unprocessed, "unprocessed count");
equal(manifest.quality_verified, false, "conversion is not quality verification");
equal(manifest.images.filter(i => i.included).length, actual.images.length, "included coverage");
equal(actual.images.length, expected.images.length, "image count");
equal(actual.annotations.length, expected.annotations.length, "annotation count");
equal(actual.categories, expected.categories, "category IDs and names");
check(new Set(actual.images.map(i => i.id)).size === actual.images.length, "duplicate image IDs");
check(new Set(actual.annotations.map(a => a.id)).size === actual.annotations.length, "duplicate annotation IDs");
check(new Set(actual.categories.map(c => c.id)).size === actual.categories.length, "duplicate category IDs");
for (const [kind, records] of [["images", actual.images], ["objects", actual.annotations], ["categories", actual.categories]]) {
  const mapping = manifest.id_mappings[kind];
  const values = Object.values(mapping);
  check(values.every(id => Number.isSafeInteger(id) && id >= 0), `invalid ${kind} mapping ID`);
  check(new Set(values).size === values.length, `duplicate ${kind} mapping ID`);
  for (const record of records) check(values.includes(record.id), `missing ${kind} core mapping`);
}
for (const annotation of actual.annotations) {
  check(actual.images.some(i => i.id === annotation.image_id), "unknown image reference");
  check(actual.categories.some(c => c.id === annotation.category_id), "unknown category reference");
}
for (const image of expected.images) {
  const found = actual.images.find(i => i.id === image.id);
  check(found, `missing image ${image.id}`);
  equal([found.width, found.height], [image.width, image.height], "raw dimensions");
  check(found.file_name.replaceAll("\\", "/").endsWith(image.suffix), `wrong original path ${image.id}`);
  check(await Bun.file(found.file_name).exists(), `unresolvable image path ${image.id}`);
}
for (const annotation of expected.annotations) {
  const found = actual.annotations.find(a => a.id === annotation.id);
  check(found, `missing annotation ${annotation.id}`);
  equal(found.image_id, annotation.image_id, "image association");
  equal(found.category_id, annotation.category_id, "category association");
  equal(found.bbox, annotation.bbox, "literal float coordinates");
  check(found.bbox.every(Number.isFinite), "nonfinite coordinate");
}
for (const [status, count] of Object.entries(expected.statuses)) {
  equal(manifest.images.filter(i => i.status === status).length, count, `status ${status}`);
}
console.log(`COCO independent verification PASS: ${actual.images.length} images, ${actual.annotations.length} boxes, revision ${manifest.revision}`);
