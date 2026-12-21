#!/usr/bin/env node
// Validates the AI-first documentation artifacts (llms.txt, llms-full.txt and
// the machine-readable JSON under public/machine/). Dependency-free.
//
// Checks:
//   - llms.txt has the llmstxt.org structure: H1, blockquote summary, ## Docs.
//   - every site link in llms.txt resolves to a file the build emits.
//   - every machine JSON document is valid JSON with its required keys.
//   - no local absolute path or credential-like value appears in the artifacts.
//   - llms-full.txt contains every English documentation page.
//   - releases.json agrees with CHANGELOG.md (version and date).

import fs from 'node:fs';
import path from 'node:path';

import { DOCS_DIR, REPO_ROOT, WEBSITE_DIR } from './lib/paths.mjs';

const PUBLIC_DIR = path.join(WEBSITE_DIR, 'public');
const MACHINE_DIR = path.join(PUBLIC_DIR, 'machine');
const DIST_DIR = path.join(WEBSITE_DIR, 'dist');

const SITE_ORIGIN = 'https://mao2009.github.io';
const BASE_PATH = '/OpenDumper';
const SITE_URL = `${SITE_ORIGIN}${BASE_PATH}/`;

const LLMS_TXT = path.join(PUBLIC_DIR, 'llms.txt');
const LLMS_FULL_TXT = path.join(PUBLIC_DIR, 'llms-full.txt');
const MACHINE_FILES = {
  'cli.json': path.join(MACHINE_DIR, 'cli.json'),
  'mcp.json': path.join(MACHINE_DIR, 'mcp.json'),
  'version.json': path.join(MACHINE_DIR, 'version.json'),
  'releases.json': path.join(MACHINE_DIR, 'releases.json'),
};

const failures = [];

function fail(message) {
  failures.push(message);
}

function walk(directory) {
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...walk(full));
    } else {
      files.push(full);
    }
  }
  return files;
}

function readText(file, label) {
  if (!fs.existsSync(file)) {
    fail(`${label}: missing (run "pnpm generate:ai")`);
    return null;
  }
  return fs.readFileSync(file, 'utf8');
}

function readJson(file, label) {
  const text = readText(file, label);
  if (text === null) {
    return null;
  }
  try {
    return JSON.parse(text);
  } catch (error) {
    fail(`${label}: invalid JSON (${error.message})`);
    return null;
  }
}

function requireKeys(object, label, keys) {
  for (const key of keys) {
    if (!(key in object)) {
      fail(`${label}: missing required key "${key}"`);
    }
  }
}

// Files the build emits: everything in public/ (copied verbatim) plus one
// index.html per documentation page. dist/ is added when it has been built.
function buildTargets() {
  const targets = new Set();
  if (fs.existsSync(PUBLIC_DIR)) {
    for (const file of walk(PUBLIC_DIR)) {
      targets.add(path.relative(PUBLIC_DIR, file).split(path.sep).join('/'));
    }
  }
  for (const page of walk(DOCS_DIR)) {
    if (!page.endsWith('.md')) {
      continue;
    }
    const slug = path
      .relative(DOCS_DIR, page)
      .split(path.sep)
      .join('/')
      .replace(/\.md$/, '');
    targets.add(slug === 'index' ? 'index.html' : `${slug}/index.html`);
  }
  if (fs.existsSync(DIST_DIR)) {
    for (const file of walk(DIST_DIR)) {
      targets.add(path.relative(DIST_DIR, file).split(path.sep).join('/'));
    }
  }
  return targets;
}

function resolveTarget(pathname, targets) {
  if (pathname !== BASE_PATH && !pathname.startsWith(`${BASE_PATH}/`)) {
    return { ok: false, reason: `points outside ${BASE_PATH}` };
  }
  let relative = decodeURIComponent(pathname.slice(BASE_PATH.length)).replace(/^\/+/, '');
  if (relative === '') {
    relative = 'index.html';
  } else if (relative.endsWith('/')) {
    relative = `${relative}index.html`;
  } else if (!path.extname(relative)) {
    relative = `${relative}/index.html`;
  }
  return targets.has(relative)
    ? { ok: true, relative }
    : { ok: false, reason: `no built file for ${relative}` };
}

const llms = readText(LLMS_TXT, 'llms.txt');
if (llms !== null) {
  const lines = llms.split('\n');
  if (!/^# \S/.test(lines[0] ?? '')) {
    fail('llms.txt: the first line must be an H1 ("# OpenDumper")');
  }
  if (!lines.some((line) => /^> \S/.test(line))) {
    fail('llms.txt: missing the blockquote one-line summary');
  }
  if (!/^## Docs$/m.test(llms)) {
    fail('llms.txt: missing the "## Docs" section');
  }

  const targets = buildTargets();
  let siteLinks = 0;
  for (const match of llms.matchAll(/\]\(([^)]+)\)/g)) {
    const raw = match[1].trim();
    let url;
    try {
      url = new URL(raw, SITE_URL);
    } catch {
      fail(`llms.txt: invalid link ${JSON.stringify(raw)}`);
      continue;
    }
    if (url.origin !== SITE_ORIGIN) {
      continue;
    }
    siteLinks += 1;
    const result = resolveTarget(url.pathname, targets);
    if (!result.ok) {
      fail(`llms.txt: ${raw} does not resolve (${result.reason})`);
    }
  }
  if (siteLinks === 0) {
    fail('llms.txt: no site links found');
  }
}

const full = readText(LLMS_FULL_TXT, 'llms-full.txt');
if (full !== null) {
  const sourceUrls = new Set(
    full
      .split('\n')
      .filter((line) => line.startsWith('Source: '))
      .map((line) => line.slice('Source: '.length).trim()),
  );
  const englishPages = fs
    .readdirSync(DOCS_DIR, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith('.md'))
    .map((entry) => entry.name.slice(0, -'.md'.length));
  for (const slug of englishPages) {
    const url = slug === 'index' ? SITE_URL : `${SITE_URL}${slug}/`;
    if (!sourceUrls.has(url)) {
      fail(`llms-full.txt: missing the English page ${url}`);
    }
  }
}

const cli = readJson(MACHINE_FILES['cli.json'], 'machine/cli.json');
if (cli) {
  requireKeys(cli, 'machine/cli.json', ['schema_version', 'cli', 'commands', 'exit_codes']);
}

const mcp = readJson(MACHINE_FILES['mcp.json'], 'machine/mcp.json');
if (mcp) {
  requireKeys(mcp, 'machine/mcp.json', [
    'schema_version',
    'implementation_status',
    'transport',
    'tools',
  ]);
}

const version = readJson(MACHINE_FILES['version.json'], 'machine/version.json');
if (version) {
  requireKeys(version, 'machine/version.json', [
    'name',
    'version',
    'release_date',
    'repository',
    'website',
    'docs',
    'platform',
    'status',
  ]);
  if (version.website !== SITE_URL) {
    fail(`machine/version.json: website is ${JSON.stringify(version.website)}, expected ${SITE_URL}`);
  }
}

const releases = readJson(MACHINE_FILES['releases.json'], 'machine/releases.json');
if (releases) {
  requireKeys(releases, 'machine/releases.json', ['schema_version', 'latest', 'releases']);
  if (!Array.isArray(releases.releases) || releases.releases.length === 0) {
    fail('machine/releases.json: "releases" must be a non-empty array');
  } else {
    const changelog = [];
    const changelogText = fs.readFileSync(path.join(REPO_ROOT, 'CHANGELOG.md'), 'utf8');
    for (const match of changelogText.matchAll(/^## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})$/gm)) {
      changelog.push({ version: match[1], date: match[2] });
    }
    for (const entry of releases.releases) {
      requireKeys(entry, `machine/releases.json: release ${entry.version ?? '?'}`, [
        'version',
        'date',
        'assets',
        'checksums_file',
        'notes_url',
        'not_provided',
      ]);
      const known = changelog.find((release) => release.version === entry.version);
      if (!known) {
        fail(`machine/releases.json: ${entry.version} is not in CHANGELOG.md`);
      } else if (known.date !== entry.date) {
        fail(
          `machine/releases.json: ${entry.version} is dated ${entry.date} but CHANGELOG.md says ${known.date}`,
        );
      }
    }
    for (const known of changelog) {
      if (!releases.releases.some((entry) => entry.version === known.version)) {
        fail(`machine/releases.json: CHANGELOG.md release ${known.version} is missing`);
      }
    }
  }
}

const artifacts = [LLMS_TXT, LLMS_FULL_TXT, ...Object.values(MACHINE_FILES)]
  .filter((file) => fs.existsSync(file))
  .map((file) => ({ file: path.relative(WEBSITE_DIR, file), text: fs.readFileSync(file, 'utf8') }));
const forbidden = [
  { label: 'home directory path', pattern: /\/home\// },
  { label: 'macOS user path', pattern: /\/Users\// },
  { label: 'root home path', pattern: /\/root\// },
  { label: 'temporary path', pattern: /\/tmp\// },
  { label: 'Windows absolute path', pattern: /[A-Za-z]:\\\\/ },
  { label: 'file URL', pattern: /file:\/\// },
  { label: 'timestamp', pattern: /\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/ },
  {
    label: 'credential-like key',
    pattern: /\b(?:api[_-]?key|secret|password|passwd|access[_-]?token|authorization)\b/i,
  },
];
for (const { file, text } of artifacts) {
  for (const { label, pattern } of forbidden) {
    const match = text.match(pattern);
    if (match) {
      fail(`${file}: contains a ${label}: ${JSON.stringify(match[0])}`);
    }
  }
}

if (failures.length > 0) {
  process.stderr.write(
    `check:ai failed:\n${failures.map((failure) => `  - ${failure}`).join('\n')}\n`,
  );
  process.exit(1);
}

process.stdout.write(
  'check:ai: OK (llms.txt structure and links, llms-full.txt pages, 4 machine JSON documents, release data)\n',
);
