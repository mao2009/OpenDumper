// Tests for the pure validation logic in check-ai.mjs and the shared helpers
// in check-machine.mjs. Negative cases use a /tmp copy, never the repository.

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  REPOSITORY_URL,
  SITE_URL,
  absoluteUrlsInText,
  classifyUrl,
  findForbiddenInArtifactText,
  formatStaleVersion,
  scanStaleVersions,
  validateNotProvided,
  validatePlatform,
  validateVersionSet,
} from '../check-ai.mjs';
import { decodeUtf8Fatal, forbiddenPatterns, findForbidden } from '../check-machine.mjs';

test('URL classification separates site, repository, external and invalid', () => {
  assert.equal(classifyUrl(`${SITE_URL}download/`), 'site');
  assert.equal(classifyUrl('https://mao2009.github.io/OpenDumper'), 'site');
  assert.equal(classifyUrl(REPOSITORY_URL), 'repository');
  assert.equal(classifyUrl(`${REPOSITORY_URL}/releases/tag/v0.1.0`), 'repository');
  assert.equal(classifyUrl('https://example.com/'), 'external');
  assert.equal(classifyUrl('/OpenDumper/download/'), 'invalid');
  assert.equal(classifyUrl(''), 'invalid');
  assert.equal(classifyUrl('file:///home/user/x'), 'invalid');
});

test('absolute URLs are extracted from Markdown text', () => {
  const urls = absoluteUrlsInText(`- [Download](${SITE_URL}download/)\n- [Repo](${REPOSITORY_URL})\n`);
  assert.deepEqual(urls, [`${SITE_URL}download/`, REPOSITORY_URL]);
});

test('version set is accepted only when every source agrees', () => {
  const consistent = {
    cargoVersion: '0.1.0',
    changelogLatest: '0.1.0',
    releasesLatest: '0.1.0',
    versionJsonVersion: '0.1.0',
  };
  assert.deepEqual(validateVersionSet(consistent), []);
  const mismatched = validateVersionSet({ ...consistent, versionJsonVersion: '0.2.0' });
  assert.equal(mismatched.length, 1);
  assert.match(mismatched[0], /version mismatch/);
  assert.match(mismatched[0], /machine\/version\.json version=0\.2\.0/);
  assert.match(validateVersionSet({ ...consistent, cargoVersion: null })[0], /Cargo\.toml.*missing/);
});

test('platform object must agree with the releases.json platform text', () => {
  assert.deepEqual(validatePlatform({ os: 'Linux', architecture: 'x86_64' }, 'Linux x86_64'), []);
  const errors = validatePlatform({ os: 'Linux', architecture: 'aarch64' }, 'Linux x86_64');
  assert.equal(errors.length, 1);
  assert.match(errors[0], /platform mismatch/);
});

test('not_provided entries must appear on both Download pages', () => {
  const entries = ['deb package', 'SBOM'];
  const pages = [
    { label: 'download.md', text: 'Not provided: deb package, SBOM.' },
    { label: 'ja/download.md', text: '提供していません: deb パッケージ、SBOM。' },
  ];
  assert.deepEqual(
    validateNotProvided({ entries, downloadPages: pages, releaseNotes: 'Not provided: deb, SBOM.' })
      .errors,
    [],
  );
  const missing = validateNotProvided({
    entries,
    downloadPages: [{ label: 'download.md', text: 'Not provided: deb package.' }],
    releaseNotes: 'Not provided: deb.',
  });
  assert.equal(missing.errors.length, 1);
  assert.match(missing.errors[0], /download\.md: missing not-provided entry "SBOM"/);
});

test('wrapped Not provided statements keep their continuation lines', () => {
  const result = validateNotProvided({
    entries: [
      'deb package',
      'rpm package',
      'cryptographic signatures',
      'SBOM',
      'architectures other than x86_64',
    ],
    downloadPages: [
      {
        label: 'download.md',
        text: 'Not provided: deb package, rpm package, cryptographic signatures, SBOM, architectures other than x86_64.',
      },
    ],
    releaseNotes:
      'Not provided: deb/rpm packages,\narchitectures other than x86_64, cryptographic signatures and an SBOM.\n\nNext paragraph.',
  });
  assert.deepEqual(result.errors, []);
  assert.deepEqual(result.extras, []);
});

test('not-provided matching is limited to the not-provided clause', () => {
  const result = validateNotProvided({
    entries: ['deb package'],
    downloadPages: [{ label: 'download.md', text: 'Debug builds are available.\n\nNot provided: rpm package.' }],
    releaseNotes: 'Not provided: rpm.',
  });
  assert.ok(result.errors.some((error) => /missing not-provided entry "deb package"/.test(error)));
});

test('release notes categories absent from releases.json are reported as extras', () => {
  const result = validateNotProvided({
    entries: ['deb package'],
    downloadPages: [{ label: 'download.md', text: 'Not provided: deb package, SBOM.' }],
    releaseNotes: 'Not provided: deb packages and an SBOM.',
  });
  assert.deepEqual(result.extras, ['SBOM']);
  assert.ok(result.errors.some((error) => /release notes state "SBOM"/.test(error)));
});

test('stale-version scan reports file:line for the three version patterns', () => {
  const files = [
    {
      file: 'src/content/docs/download.md',
      text: [
        'current: opendumper-0.1.0-x86_64-unknown-linux-gnu.tar.gz',
        'old: opendumper-0.0.9-x86_64-unknown-linux-gnu.tar.gz',
        'old url: https://github.com/mao2009/OpenDumper/releases/tag/v0.0.8',
        'version=0.0.7 # install variable',
      ].join('\n'),
    },
  ];
  const findings = scanStaleVersions({ expectedVersion: '0.1.0', files });
  assert.equal(findings.length, 3);
  assert.deepEqual(
    findings.map((finding) => [finding.kind, finding.found, finding.line]),
    [['release archive', '0.0.9', 2], ['release URL', '0.0.8', 3], ['install variable', '0.0.7', 4]],
  );
  assert.match(formatStaleVersion(findings)[0], /download\.md:2: stale release archive 0\.0\.9 \(expected 0\.1\.0\)/);
});

test('stale-version scan exempts changelog pages and historical lines', () => {
  const findings = scanStaleVersions({
    expectedVersion: '0.1.0',
    files: [
      { file: 'src/content/docs/changelog.md', text: 'opendumper-0.0.9-x86_64-unknown-linux-gnu.tar.gz' },
      { file: 'src/content/docs/download.md', text: 'Historical release: opendumper-0.0.9-x86_64-unknown-linux-gnu.tar.gz' },
    ],
  });
  assert.deepEqual(findings, []);
});

test('stale-version scan on a /tmp copy never mutates the repository', () => {
  const repositoryPage = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../src/content/docs/download.md');
  const original = fs.readFileSync(repositoryPage);
  const originalHash = crypto.createHash('sha256').update(original).digest('hex');
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'opendumper-stale-'));
  const copy = path.join(directory, 'download.md');
  fs.writeFileSync(copy, original.toString('utf8').replace('version=0.1.0', 'version=0.0.1'));
  const findings = scanStaleVersions({
    expectedVersion: '0.1.0',
    files: [{ file: copy, text: fs.readFileSync(copy, 'utf8') }],
  });
  assert.equal(findings.length, 1);
  assert.equal(findings[0].kind, 'install variable');
  assert.equal(findings[0].found, '0.0.1');
  const afterHash = crypto.createHash('sha256').update(fs.readFileSync(repositoryPage)).digest('hex');
  assert.equal(afterHash, originalHash, 'the repository page must not change');
});

test('a /tmp version.json copy with a mismatched version is rejected', () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'opendumper-version-'));
  const file = path.join(directory, 'version.json');
  fs.writeFileSync(file, JSON.stringify({ version: '9.9.9' }));
  const versionJson = JSON.parse(fs.readFileSync(file, 'utf8'));
  const errors = validateVersionSet({
    cargoVersion: '0.1.0',
    changelogLatest: '0.1.0',
    releasesLatest: '0.1.0',
    versionJsonVersion: versionJson.version,
  });
  assert.equal(errors.length, 1);
  assert.match(errors[0], /9\.9\.9/);
});

test('invalid UTF-8 fails instead of becoming U+FFFD', () => {
  assert.equal(decodeUtf8Fatal(Buffer.from('OpenDumper v0.1.0', 'utf8')), 'OpenDumper v0.1.0');
  assert.throws(() => decodeUtf8Fatal(Buffer.from([0x4f, 0x4b, 0xff, 0xfe])), /decode|UTF-8/i);
});

test('forbidden patterns cover paths, credentials and the local username', () => {
  const patterns = forbiddenPatterns('loach');
  const labels = findForbidden('/home/loach/work file:///x api_key: abc', patterns).map(
    (finding) => finding.label,
  );
  assert.ok(labels.includes('home directory path'));
  assert.ok(labels.includes('file URL'));
  assert.ok(labels.includes('credential-like key'));
  assert.ok(labels.includes('local username'));
});

test('copyright attribution lines are exempt from the username pattern only', () => {
  const patterns = forbiddenPatterns('loach');
  assert.deepEqual(findForbiddenInArtifactText('Copyright (c) 2026 loach\n', patterns), []);
  const leak = findForbiddenInArtifactText('generated by loach\n', patterns);
  assert.deepEqual(leak.map((finding) => finding.label), ['local username']);
  const pathLeak = findForbiddenInArtifactText('/home/loach/dumps\n', patterns).map((finding) => finding.label);
  assert.ok(pathLeak.includes('home directory path'));
});
