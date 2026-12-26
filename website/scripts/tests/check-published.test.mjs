// Tests for check-published.mjs. These are offline: the request list and the
// validation helpers are tested, the live site is never contacted.

import assert from 'node:assert/strict';
import test from 'node:test';

import {
  DEFAULT_BASE,
  PAGE_SLUGS,
  checkPublished,
  classifyRedirect,
  contentTypeMatches,
  normalizeBase,
  parseArgs,
  requestPaths,
  validateJsonDocument,
} from '../check-published.mjs';

test('default base is the deployed site URL', () => {
  assert.equal(DEFAULT_BASE, 'https://mao2009.github.io/OpenDumper/');
});

test('normalizeBase keeps the path and adds a trailing slash', () => {
  assert.equal(normalizeBase('https://example.com/site'), 'https://example.com/site/');
  assert.equal(normalizeBase('https://example.com/site/'), 'https://example.com/site/');
  assert.throws(() => normalizeBase('ftp://example.com/'), /http\(s\)/);
});

test('request list covers 13 English and 13 Japanese pages plus the artifacts', () => {
  const entries = requestPaths();
  assert.equal(PAGE_SLUGS.length, 13);
  assert.equal(entries.filter((entry) => entry.kind === 'html').length, 27);
  assert.ok(entries.some((entry) => entry.label === '/'));
  assert.ok(entries.some((entry) => entry.label === '/ja/'));
  for (const name of ['cli', 'mcp', 'version', 'releases']) {
    assert.ok(entries.some((entry) => entry.path === `machine/${name}.json`));
  }
  for (const file of ['llms.txt', 'llms-full.txt', 'sitemap-index.xml']) {
    assert.ok(entries.some((entry) => entry.path === file));
  }
  assert.ok(entries.some((entry) => entry.kind === 'html' && entry.path === '404.html'));
  assert.ok(
    entries.some((entry) => entry.kind === 'missing' && entry.path === 'this-page-does-not-exist-check/'),
  );
  assert.equal(
    new Set(entries.map((entry) => entry.path)).size,
    entries.length,
    'the request list must not contain duplicates',
  );
});

test('parseArgs applies defaults and reads every flag', () => {
  const defaults = parseArgs([]);
  assert.equal(defaults.base, DEFAULT_BASE);
  assert.equal(defaults.timeout, 15000);
  assert.equal(defaults.retries, 2);
  assert.equal(defaults.maxRequests, 100);
  assert.equal(defaults.delay, 1000);
  const options = parseArgs([
    '--base',
    'https://example.com/site',
    '--timeout=1000',
    '--retries',
    '3',
    '--max-requests',
    '10',
    '--delay',
    '0',
  ]);
  assert.equal(options.base, 'https://example.com/site/');
  assert.equal(options.timeout, 1000);
  assert.equal(options.retries, 3);
  assert.equal(options.maxRequests, 10);
  assert.equal(options.delay, 0);
});

test('parseArgs rejects unknown flags and invalid numbers', () => {
  assert.throws(() => parseArgs(['--nope']), /unknown option/);
  assert.throws(() => parseArgs(['--timeout', 'soon']), /--timeout/);
  assert.throws(() => parseArgs(['--retries', '-1']), /--retries/);
  assert.throws(() => parseArgs(['--max-requests']), /--max-requests/);
});

test('redirects are allowed only within the host and under the base path', () => {
  const base = 'https://mao2009.github.io/OpenDumper/';
  const requestUrl = `${base}download/`;
  assert.deepEqual(classifyRedirect('/OpenDumper/ja/download/', requestUrl, base), {
    allowed: true,
    target: 'https://mao2009.github.io/OpenDumper/ja/download/',
  });
  assert.equal(
    classifyRedirect('https://evil.example/OpenDumper/', requestUrl, base).allowed,
    false,
  );
  assert.equal(
    classifyRedirect('https://mao2009.github.io/other/', requestUrl, base).allowed,
    false,
  );
  assert.equal(classifyRedirect(undefined, requestUrl, base).allowed, false);
});

test('content types are matched per artifact kind', () => {
  assert.equal(contentTypeMatches('html', 'text/html; charset=utf-8'), true);
  assert.equal(contentTypeMatches('text', 'text/plain; charset=utf-8'), true);
  assert.equal(contentTypeMatches('json', 'application/json'), true);
  assert.equal(contentTypeMatches('xml', 'application/xml'), true);
  assert.equal(contentTypeMatches('script', 'application/x-sh'), true);
  assert.equal(contentTypeMatches('script', 'text/plain; charset=utf-8'), true);
  assert.equal(contentTypeMatches('script', 'text/html; charset=utf-8'), false);
  assert.equal(contentTypeMatches('html', 'application/json'), false);
  assert.equal(contentTypeMatches('json', 'text/html'), false);
});

test('JSON documents are validated for keys, version and MCP status', () => {
  const options = { base: DEFAULT_BASE, cargoVersion: '0.1.0' };
  const version = {
    name: 'OpenDumper',
    version: '0.1.0',
    release_date: '2026-12-21',
    repository: 'https://github.com/mao2009/OpenDumper',
    website: DEFAULT_BASE,
    docs: {},
    platform: {},
    status: {},
  };
  assert.deepEqual(validateJsonDocument('version', version, options), []);
  assert.match(validateJsonDocument('version', { ...version, version: '9.9.9' }, options)[0], /Cargo\.toml/);
  assert.match(
    validateJsonDocument('version', { ...version, website: 'https://example.com/' }, options)[0],
    /website/,
  );
  assert.match(
    validateJsonDocument(
      'mcp',
      { schema_version: 1, implementation_status: 'implemented', transport: 'stdio', tools: [] },
      options,
    )[0],
    /not_implemented/,
  );
  assert.match(validateJsonDocument('cli', { schema_version: 1 }, options)[0], /missing required key/);
});

test('a failed request is recorded and the remaining entries are still checked', async () => {
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async (url) => {
    if (String(url).includes('llms.txt')) throw new Error('network down');
    return new Response('body', { status: 200, headers: { 'content-type': 'text/html' } });
  };
  try {
    const { results } = await checkPublished(
      parseArgs(['--delay', '0', '--retries', '0', '--max-requests', '1000']),
    );
    const failed = results.find((result) => result.label === '/llms.txt');
    assert.equal(failed.ok, false);
    assert.match(failed.problems[0], /network down/);
    assert.equal(results.length, requestPaths().length);
  } finally {
    globalThis.fetch = originalFetch;
  }
});

const HTML_HEADERS = { 'content-type': 'text/html; charset=utf-8' };

function htmlResponse(body = '<!doctype html><title>page</title>', status = 200) {
  return new Response(body, { status, headers: HTML_HEADERS });
}

function isMissingUrl(url) {
  return url.includes('this-page-does-not-exist-check/');
}

function is404Page(url) {
  return url.endsWith('/404.html');
}

// Runs the whole check against a mocked fetch. `handler` receives the request
// URL and returns a Response (or throws to simulate a network failure).
async function checkWithFetch(handler) {
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async (url) => handler(String(url));
  try {
    const { results } = await checkPublished(
      parseArgs(['--delay', '0', '--retries', '0', '--max-requests', '1000']),
    );
    return results;
  } finally {
    globalThis.fetch = originalFetch;
  }
}

function findResult(results, label) {
  const result = results.find((entry) => entry.label === label);
  assert.ok(result, `missing result for ${label}`);
  return result;
}

test('a normal page served with HTTP 200 passes', async () => {
  const results = await checkWithFetch(() => htmlResponse());
  const result = findResult(results, '/');
  assert.equal(result.ok, true, result.problems.join('; '));
  assert.equal(result.status, 200);
});

test('/404.html served with HTTP 200 passes', async () => {
  const results = await checkWithFetch(() => htmlResponse('<!doctype html><title>404</title>'));
  const result = findResult(results, '/404.html');
  assert.equal(result.ok, true, result.problems.join('; '));
  assert.equal(result.status, 200);
});

test('a deliberately missing URL served with HTTP 404 passes', async () => {
  const results = await checkWithFetch((url) =>
    isMissingUrl(url) ? htmlResponse('not found', 404) : htmlResponse(),
  );
  const result = findResult(results, '/this-page-does-not-exist-check/');
  assert.equal(result.ok, true, result.problems.join('; '));
  assert.equal(result.status, 404);
});

test('/404.html served with HTTP 404 fails', async () => {
  const results = await checkWithFetch((url) => (is404Page(url) ? htmlResponse('not found', 404) : htmlResponse()));
  const result = findResult(results, '/404.html');
  assert.equal(result.ok, false);
  assert.match(result.problems.join('; '), /expected 200, got 404/);
});

test('a missing URL answered with HTTP 200 fails as a soft 404', async () => {
  const results = await checkWithFetch(() => htmlResponse());
  const result = findResult(results, '/this-page-does-not-exist-check/');
  assert.equal(result.ok, false);
  assert.match(result.problems.join('; '), /expected 404, got 200/);
});

test('a normal page served with HTTP 404 fails', async () => {
  const results = await checkWithFetch((url) =>
    url.endsWith('/download/') ? htmlResponse('not found', 404) : htmlResponse(),
  );
  const result = findResult(results, '/download/');
  assert.equal(result.ok, false);
  assert.match(result.problems.join('; '), /expected 200, got 404/);
});

test('an HTTP 500 response fails', async () => {
  const results = await checkWithFetch((url) =>
    url.endsWith('/download/') ? htmlResponse('server error', 500) : htmlResponse(),
  );
  const result = findResult(results, '/download/');
  assert.equal(result.ok, false);
  assert.match(result.problems.join('; '), /expected 200, got 500/);
});

test('a network failure or timeout fails', async () => {
  const results = await checkWithFetch((url) => {
    if (url.endsWith('/download/')) throw new Error('request timed out');
    return htmlResponse();
  });
  const result = findResult(results, '/download/');
  assert.equal(result.ok, false);
  assert.match(result.problems[0], /request timed out/);
});

test('an empty response body fails', async () => {
  const results = await checkWithFetch((url) =>
    url.endsWith('/download/') ? htmlResponse('   ') : htmlResponse(),
  );
  const result = findResult(results, '/download/');
  assert.equal(result.ok, false);
  assert.match(result.problems.join('; '), /empty body/);
});

test('an invalid JSON artifact body fails', async () => {
  const results = await checkWithFetch((url) =>
    url.endsWith('/machine/cli.json')
      ? new Response('not json', { status: 200, headers: { 'content-type': 'application/json' } })
      : htmlResponse(),
  );
  const result = findResult(results, '/machine/cli.json');
  assert.equal(result.ok, false);
  assert.match(result.problems.join('; '), /invalid JSON/);
});
