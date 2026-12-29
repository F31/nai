import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';

// Archived snapshots under `tests/legacy/` are original evidence, not runnable
// suites (see `tests/legacy/v311/README.md`). The V4.8 registry judge was
// retired on 2026-12-29; the one judgement worth keeping from it is that the
// archived bytes stay byte-for-byte what the manifests recorded.
const sha256 = async filePath =>
  createHash('sha256').update(await readFile(filePath)).digest('hex');

test('V3.11 archived snapshot bytes and status provenance remain intact', async () => {
  const manifest = JSON.parse(await readFile('tests/legacy/v311/manifest.json', 'utf8'));
  const entries = Object.entries(manifest);
  assert.ok(entries.length > 0, 'the V3.11 manifest must name at least one archived file');
  for (const [name, record] of entries) {
    assert.equal(await sha256(`tests/legacy/v311/${name}`), record.sha256, name);
  }
});

test('V4.3 archived registry snapshot and its manifest agree', async () => {
  const raw = await readFile('tests/legacy/v43/registry.yaml');
  const manifest = JSON.parse(await readFile('tests/legacy/v43/manifest.json', 'utf8'));
  assert.equal(createHash('sha256').update(raw).digest('hex'), manifest['registry.yaml'].sha256);
  const archived = JSON.parse(raw);
  assert.equal(archived.acceptance.length, 90, 'the archived V4.3 acceptance set must stay at its snapshot size');
});
