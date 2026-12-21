// Tests for the determinism comparison in check-determinism.mjs.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import { compareSnapshots, hashFile, snapshot } from '../check-determinism.mjs';

test('identical snapshots have no differences', () => {
  const before = new Map([
    ['llms.txt', 'aaaa'],
    ['machine/version.json', 'bbbb'],
  ]);
  const after = new Map([
    ['llms.txt', 'aaaa'],
    ['machine/version.json', 'bbbb'],
  ]);
  assert.deepEqual(compareSnapshots(before, after), []);
});

test('a changed hash is reported (non-deterministic output simulation)', () => {
  const before = new Map([['llms.txt', 'aaaa']]);
  const after = new Map([['llms.txt', 'bbbb']]);
  const differences = compareSnapshots(before, after);
  assert.equal(differences.length, 1);
  assert.match(differences[0], /llms\.txt: changed \(aaaa -> bbbb\)/);
});

test('a removed file and a still-missing file are reported', () => {
  const before = new Map([
    ['a.md', 'hash-a'],
    ['b.json', null],
  ]);
  const after = new Map([
    ['a.md', null],
    ['b.json', null],
  ]);
  const differences = compareSnapshots(before, after);
  assert.equal(differences.length, 2);
  assert.match(differences[0], /a\.md: removed by generation/);
  assert.match(differences[1], /b\.json: still missing after generation/);
});

test('snapshot detects a modified /tmp file', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'opendumper-determinism-'));
  const file = path.join(directory, 'output.txt');
  fs.writeFileSync(file, 'first');
  const before = snapshot([file]);
  fs.writeFileSync(file, 'second');
  const after = snapshot([file]);
  assert.notEqual(hashFile(file), before.get(file));
  assert.equal(compareSnapshots(before, after).length, 1);
});
