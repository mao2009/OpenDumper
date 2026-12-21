// Tests for check-links.mjs: an empty or incomplete build must fail, not pass
// with zero links.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import { checkLinks, countFailures } from '../check-links.mjs';

test('zero HTML files is a failure', () => {
  const failures = countFailures({ htmlFiles: 0, occurrences: 0 });
  assert.equal(failures.length, 2);
  assert.match(failures[0], /no HTML files/);
  assert.match(failures[1], /no internal link occurrences/);
});

test('zero internal link occurrences is a failure even with HTML files', () => {
  const failures = countFailures({ htmlFiles: 3, occurrences: 0 });
  assert.equal(failures.length, 1);
  assert.match(failures[0], /no internal link occurrences/);
});

test('a complete build passes the summary rule', () => {
  assert.deepEqual(countFailures({ htmlFiles: 3, occurrences: 10 }), []);
});

test('an empty /tmp dist directory fails instead of reporting OK', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'opendumper-links-'));
  const result = checkLinks(directory);
  assert.equal(result.htmlFiles, 0);
  assert.equal(result.occurrences, 0);
  assert.equal(result.failures.length, 2);
});

test('a /tmp dist with one page and one working internal link passes', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'opendumper-links-'));
  fs.mkdirSync(path.join(directory, 'download'), { recursive: true });
  fs.writeFileSync(path.join(directory, 'download', 'index.html'), '<html><body>download</body></html>');
  fs.writeFileSync(
    path.join(directory, 'index.html'),
    '<html><body><a href="/OpenDumper/download/">Download</a></body></html>',
  );
  const result = checkLinks(directory);
  assert.deepEqual(result.failures, []);
  assert.equal(result.occurrences, 1);
});

test('a /tmp dist with a broken internal link fails', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'opendumper-links-'));
  fs.writeFileSync(
    path.join(directory, 'index.html'),
    '<html><body><a href="/OpenDumper/missing/">Missing</a></body></html>',
  );
  const result = checkLinks(directory);
  assert.equal(result.failures.length, 1);
  assert.match(result.failures[0], /missing/);
});
