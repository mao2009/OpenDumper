#!/usr/bin/env node
// Post-publication verification of the deployed GitHub Pages site.
//
// This is NOT part of CI or the build: it talks to the live site with a plain
// anonymous fetch. Run it manually after a deployment (see website/README.md).
//
// Usage:
//   node scripts/check-published.mjs [--base URL] [--timeout MS] [--retries N]
//                                    [--max-requests N] [--delay MS]
//
// Defaults: base https://mao2009.github.io/OpenDumper/, timeout 15000 ms,
// 2 retries, 100 requests, 1000 ms between requests. Requests are sequential.
// A 429 (rate limit) is reported as a skip, never as success.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { SITE_URL, workspaceVersionFromCargo } from './check-ai.mjs';
import { REPO_ROOT } from './lib/paths.mjs';

export const DEFAULT_BASE = SITE_URL;
export const USER_AGENT = 'OpenDumper-docs-check/1.0';

// The thirteen documentation pages of each locale, from the sidebar order.
export const PAGE_SLUGS = [
  '',
  'download',
  'install',
  'getting-started',
  'cli-reference',
  'mcp-reference',
  'supported-formats',
  'compatibility',
  'architecture',
  'roadmap',
  'changelog',
  'contributing',
  'license',
];

export const REQUIRED_JSON_KEYS = {
  cli: ['schema_version', 'cli', 'commands', 'exit_codes'],
  mcp: ['schema_version', 'implementation_status', 'transport', 'tools'],
  version: ['name', 'version', 'release_date', 'repository', 'website', 'docs', 'platform', 'status'],
  releases: ['schema_version', 'latest', 'releases'],
};

export function normalizeBase(value) {
  const url = new URL(value);
  if (url.protocol !== 'https:' && url.protocol !== 'http:') {
    throw new Error(`--base must be an http(s) URL, got ${value}`);
  }
  return url.href.endsWith('/') ? url.href : `${url.href}/`;
}

function numberOption(flag, value, { min = 0 } = {}) {
  const parsed = Number(value);
  if (!Number.isFinite(parsed) || parsed < min) {
    throw new Error(`${flag} expects a number >= ${min}, got ${JSON.stringify(value)}`);
  }
  return parsed;
}

export function parseArgs(argv) {
  const options = {base: DEFAULT_BASE, timeout: 15000, retries: 2, maxRequests: 100, delay: 1000, help: false};
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    const [flag, inline] = arg.split('=');
    const take = () => {
      if (inline !== undefined) return inline;
      index += 1;
      return argv[index];
    };
    switch (flag) {
      case '--base':
        options.base = normalizeBase(take());
        break;
      case '--timeout':
        options.timeout = numberOption(flag, take(), { min: 1 });
        break;
      case '--retries':
        options.retries = numberOption(flag, take(), { min: 0 });
        break;
      case '--max-requests':
        options.maxRequests = numberOption(flag, take(), { min: 1 });
        break;
      case '--delay':
        options.delay = numberOption(flag, take(), { min: 0 });
        break;
      case '--help':
      case '-h':
        options.help = true;
        break;
      default:
        throw new Error(`unknown option ${arg}`);
    }
  }
  return options;
}

// Every URL this check requests, with the kind of response it expects.
export function requestPaths() {
  const entries = [];
  for (const slug of PAGE_SLUGS) {
    entries.push({ path: slug === '' ? '' : `${slug}/`, kind: 'html', label: slug === '' ? '/' : `/${slug}/` });
  }
  for (const slug of PAGE_SLUGS) {
    entries.push({
      path: slug === '' ? 'ja/' : `ja/${slug}/`,
      kind: 'html',
      label: slug === '' ? '/ja/' : `/ja/${slug}/`,
    });
  }
  entries.push({ path: 'llms.txt', kind: 'text', label: '/llms.txt' });
  entries.push({ path: 'llms-full.txt', kind: 'text', label: '/llms-full.txt' });
  // The installer is served as a static file; GitHub Pages may report a
  // shell-specific content type, so only an HTML error page is rejected.
  entries.push({ path: 'install.sh', kind: 'script', label: '/install.sh' });
  for (const name of ['cli', 'mcp', 'version', 'releases']) {
    entries.push({ path: `machine/${name}.json`, kind: 'json', label: `/machine/${name}.json`, name });
  }
  entries.push({ path: 'sitemap-index.xml', kind: 'xml', label: '/sitemap-index.xml' });
  entries.push({
    path: 'this-page-does-not-exist-check/',
    kind: 'missing',
    label: '/this-page-does-not-exist-check/',
  });
  // GitHub Pages serves the custom 404 page as a normal 200 response when it
  // is requested directly, so /404.html is verified like any other HTML page.
  entries.push({ path: '404.html', kind: 'html', label: '/404.html' });
  return entries;
}

export function contentTypeMatches(kind, contentType) {
  const value = (contentType ?? '').toLowerCase();
  switch (kind) {
    case 'html':
      return value.includes('text/html');
    case 'text':
      return value.includes('text/plain') || value.includes('text/markdown');
    case 'json':
      return value.includes('application/json');
    case 'xml':
      return value.includes('xml');
    case 'script':
      return !value.includes('text/html');
    case 'missing':
      return true;
    default:
      return false;
  }
}

// A redirect is only acceptable within the same host and under the base path.
export function classifyRedirect(location, requestUrl, base) {
  if (!location) return { allowed: false, reason: 'redirect without a Location header' };
  let target;
  try {
    target = new URL(location, requestUrl);
  } catch {
    return { allowed: false, reason: `invalid Location ${JSON.stringify(location)}` };
  }
  const baseUrl = new URL(base);
  if (target.host !== baseUrl.host) return { allowed: false, reason: `cross-host redirect to ${target.href}` };
  if (!target.pathname.startsWith(baseUrl.pathname)) {
    return {
      allowed: false,
      reason: `redirect outside ${baseUrl.pathname} to ${target.pathname}`,
    };
  }
  return { allowed: true, target: target.href };
}

export function validateJsonDocument(name, document, { base, cargoVersion }) {
  const errors = [];
  for (const key of REQUIRED_JSON_KEYS[name] ?? []) {
    if (!(key in document)) errors.push(`${name}.json: missing required key ${JSON.stringify(key)}`);
  }
  if (name === 'mcp' && document.implementation_status !== 'not_implemented') {
    errors.push('mcp.json: implementation_status must still be "not_implemented"');
  }
  if (name === 'version') {
    if (document.website !== base) {
      errors.push(`version.json: website ${JSON.stringify(document.website)} is not ${base}`);
    }
    if (cargoVersion && document.version !== cargoVersion) {
      errors.push(
        `version.json: version ${JSON.stringify(document.version)} does not match Cargo.toml ${cargoVersion}`,
      );
    }
  }
  return errors;
}

function sleep(milliseconds) {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

async function fetchWithRetries(url, options, state) {
  let lastError;
  for (let attempt = 0; attempt <= options.retries; attempt += 1) {
    if (state.requests >= options.maxRequests) {
      throw new Error(`request budget exhausted (--max-requests ${options.maxRequests})`);
    }
    state.requests += 1;
    try {
      const response = await fetch(url, {
        redirect: 'manual',
        credentials: 'omit',
        headers: { 'user-agent': USER_AGENT, accept: '*/*' },
        signal: AbortSignal.timeout(options.timeout),
      });
      if (response.status >= 500 && attempt < options.retries) {
        await sleep(options.delay);
        continue;
      }
      return response;
    } catch (error) {
      lastError = error;
      if (attempt < options.retries) await sleep(options.delay);
    }
  }
  throw lastError;
}

async function validateResponse(entry, response, context) {
  const contentType = response.headers.get('content-type') ?? '';
  const body = await response.text();
  const problems = [];
  if (entry.kind === 'missing') {
    if (response.status !== 404) problems.push(`expected 404, got ${response.status}`);
  } else {
    if (response.status !== 200) problems.push(`expected 200, got ${response.status}`);
    if (!contentTypeMatches(entry.kind, contentType)) {
      problems.push(`unexpected content-type ${JSON.stringify(contentType)}`);
    }
    if (body.trim() === '') problems.push('empty body');
    if (entry.kind === 'json' && response.status === 200) {
      try {
        const document = JSON.parse(body);
        problems.push(
          ...validateJsonDocument(entry.name, document, {
            base: context.options.base,
            cargoVersion: context.cargoVersion,
          }),
        );
      } catch (error) {
        problems.push(`invalid JSON (${error.message})`);
      }
    }
  }
  return {
    label: entry.label,
    status: response.status,
    ok: problems.length === 0,
    problems,
    notes: context.notes,
  };
}

async function checkEntry(entry, options, state, cargoVersion) {
  let current = new URL(entry.path, options.base).href;
  const notes = [];
  for (let hop = 0; hop <= 3; hop += 1) {
    const response = await fetchWithRetries(current, options, state);
    if (response.status === 429) {
      return {
        label: entry.label,
        status: 429,
        ok: false,
        skipped: true,
        problems: ['rate limited (429); skipped, not verified'],
        notes,
      };
    }
    if (response.status >= 300 && response.status < 400) {
      const redirect = classifyRedirect(response.headers.get('location'), current, options.base);
      if (!redirect.allowed) {
        return {
          label: entry.label,
          status: response.status,
          ok: false,
          problems: [redirect.reason],
          notes,
        };
      }
      notes.push(`redirect ${current} -> ${redirect.target}`);
      current = redirect.target;
      continue;
    }
    return validateResponse(entry, response, { options, cargoVersion, notes });
  }
  return {
    label: entry.label,
    status: 0,
    ok: false,
    problems: ['too many redirects'],
    notes,
  };
}

function cargoVersion() {
  const toml = fs.readFileSync(path.join(REPO_ROOT, 'Cargo.toml'), 'utf8');
  return workspaceVersionFromCargo(toml);
}

export async function checkPublished(options) {
  const expectedVersion = cargoVersion();
  const state = { requests: 0 };
  const results = [];
  let first = true;
  for (const entry of requestPaths()) {
    if (!first && options.delay > 0) await sleep(options.delay);
    first = false;
    try {
      results.push(await checkEntry(entry, options, state, expectedVersion));
    } catch (error) {
      // A request or body failure is reported for this entry instead of
      // aborting the whole run, so the entries checked so far stay useful.
      results.push({
        label: entry.label,
        status: 0,
        ok: false,
        skipped: false,
        problems: [error.message],
        notes: [],
      });
      if (state.requests >= options.maxRequests) break;
    }
  }
  return { results, requests: state.requests };
}

function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`check:published: ${error.message}\n`);
    process.exit(2);
  }
  if (options.help) {
    process.stdout.write(
      'Usage: node scripts/check-published.mjs [--base URL] [--timeout MS] [--retries N] [--max-requests N] [--delay MS]\n',
    );
    return;
  }
  checkPublished(options).then(
    ({ results, requests }) => {
      for (const result of results) {
        const prefix = result.skipped ? 'SKIP' : result.ok ? 'OK  ' : 'FAIL';
        const notes = result.notes.length > 0 ? ` (${result.notes.join('; ')})` : '';
        process.stdout.write(`${prefix} ${String(result.status).padEnd(3)} ${result.label}${notes}\n`);
        if (!result.ok && !result.skipped) {
          for (const problem of result.problems) process.stdout.write(`       - ${problem}\n`);
        } else if (result.skipped) {
          process.stdout.write(`       - ${result.problems.join('; ')}\n`);
        }
      }
      const failed = results.filter((result) => !result.ok && !result.skipped);
      const skipped = results.filter((result) => result.skipped);
      const verified = results.filter((result) => result.ok);
      if (failed.length > 0) {
        process.stderr.write(
          `\ncheck:published FAILED: first failure ${failed[0].label} (${failed[0].problems.join('; ')})\n`,
        );
      }
      process.stdout.write(
        `\ncheck:published: ${verified.length} verified, ${skipped.length} skipped (not verified), ${failed.length} failed, ${requests} requests against ${options.base}\n`,
      );
      if (failed.length > 0) process.exit(1);
    },
    (error) => {
      process.stderr.write(`check:published: ${error.message}\n`);
      process.exit(1);
    },
  );
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
