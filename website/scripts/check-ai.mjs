#!/usr/bin/env node
// Validates the AI-first documentation artifacts (llms.txt, llms-full.txt and
// the machine-readable JSON under public/machine/). Dependency-free.
//
// Checks:
//   - every artifact and every documentation page (English and Japanese) is
//     valid UTF-8 (invalid bytes fail instead of becoming U+FFFD).
//   - llms.txt has the llmstxt.org structure: H1, blockquote summary, ## Docs.
//   - every site link in llms.txt resolves to a file the build emits.
//   - every machine JSON document is valid JSON with its required keys.
//   - no local absolute path, username or credential-like value appears in the
//     artifacts (the same patterns check-machine.mjs uses).
//   - llms-full.txt contains every English documentation page, and every
//     "Source:" URL is absolute and under the site.
//   - releases.json agrees with CHANGELOG.md (version and date).
//   - machine/version.json, machine/releases.json, Cargo.toml and CHANGELOG.md
//     agree on the current version, and the platform fields agree.
//   - machine/cli.json and machine/mcp.json are byte-identical copies of
//     src/data/cli.json and src/data/mcp.json.
//   - site URLs are under SITE_URL and repository URLs under the repository.
//   - the not_provided set matches the Download pages and the release notes.
//   - the current-release pages do not mention a stale version.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { decodeUtf8Fatal, forbiddenPatterns } from './check-machine.mjs';
import { DATA_DIR, DOCS_DIR, REPO_ROOT, WEBSITE_DIR } from './lib/paths.mjs';

const PUBLIC_DIR = path.join(WEBSITE_DIR, 'public');
const MACHINE_DIR = path.join(PUBLIC_DIR, 'machine');
const DIST_DIR = path.join(WEBSITE_DIR, 'dist');

export const SITE_ORIGIN = 'https://mao2009.github.io';
export const BASE_PATH = '/OpenDumper';
export const SITE_URL = `${SITE_ORIGIN}${BASE_PATH}/`;
export const REPOSITORY_URL = 'https://github.com/mao2009/OpenDumper';

const LLMS_TXT = path.join(PUBLIC_DIR, 'llms.txt');
const LLMS_FULL_TXT = path.join(PUBLIC_DIR, 'llms-full.txt');
const MACHINE_FILES = {
  'cli.json': path.join(MACHINE_DIR, 'cli.json'),
  'mcp.json': path.join(MACHINE_DIR, 'mcp.json'),
  'version.json': path.join(MACHINE_DIR, 'version.json'),
  'releases.json': path.join(MACHINE_DIR, 'releases.json'),
};

// Pages that describe the current release. Any concrete version on them must
// be the current one; changelog pages are exempt because they are historical.
const CURRENT_RELEASE_PAGES = ['index.md', 'download.md', 'ja/index.md', 'ja/download.md'];
const DOWNLOAD_PAGES = ['download.md', 'ja/download.md'];

const STALE_VERSION_PATTERNS = [
  {
    kind: 'release archive',
    pattern: /opendumper-(\d+\.\d+\.\d+)-x86_64-unknown-linux-gnu\.tar\.gz/g,
  },
  {
    kind: 'release URL',
    pattern: /https:\/\/github\.com\/mao2009\/OpenDumper\/releases\/tag\/v(\d+\.\d+\.\d+)/g,
  },
  { kind: 'install variable', pattern: /\bversion=(\d+\.\d+\.\d+)/g },
];

// A line that explicitly talks about an older release is historical, not stale.
const HISTORICAL_MARKERS = [/\bhistorical\b/i, /\bolder release\b/i, /\bprevious release\b/i, /過去/, /以前/];

// Categories that can appear in "not provided" statements. aliases are matched
// case-insensitively against the English and Japanese wording of the pages.
export const NOT_PROVIDED_VOCABULARY = [
  { id: 'deb package', aliases: ['deb'] },
  { id: 'rpm package', aliases: ['rpm'] },
  {
    id: 'cryptographic signatures',
    aliases: ['cryptographic signature', 'signature', '署名'],
  },
  { id: 'SBOM', aliases: ['sbom'] },
  { id: 'crates.io package', aliases: ['crates.io'] },
  { id: 'Windows build', aliases: ['windows'] },
  { id: 'macOS build', aliases: ['macos'] },
  {
    id: 'architectures other than x86_64',
    aliases: ['architectures other than x86_64', 'x86_64 以外'],
  },
  { id: 'source tarball', aliases: ['source tarball', 'ソース tarball', 'ソースtarball'] },
  { id: 'Docker image', aliases: ['docker'] },
];

function normalizeText(text) {
  return text.toLowerCase().replace(/\s+/g, ' ').trim();
}

// Classifies a URL value: site URL, repository URL, another external URL, or
// invalid (not an absolute http(s) URL).
export function classifyUrl(value) {
  if (typeof value !== 'string' || value === '') return 'invalid';
  if (value.startsWith(SITE_URL) || value === SITE_URL.slice(0, -1)) return 'site';
  if (value === REPOSITORY_URL || value.startsWith(`${REPOSITORY_URL}/`)) return 'repository';
  try {
    const url = new URL(value);
    return url.protocol === 'http:' || url.protocol === 'https:' ? 'external' : 'invalid';
  } catch {
    return 'invalid';
  }
}

// Every entry of `values` must start with `prefix`.
export function requirePrefix(values, prefix, label) {
  const errors = [];
  for (const { field, value } of values) {
    if (typeof value !== 'string' || !value.startsWith(prefix)) {
      errors.push(`${label}: ${field} is ${JSON.stringify(value)}, expected a URL under ${prefix}`);
    }
  }
  return errors;
}

export function workspaceVersionFromCargo(tomlText) {
  const section = tomlText.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/)?.[1] ?? '';
  return section.match(/^version\s*=\s*"([^"]+)"/m)?.[1] ?? null;
}

export function changelogReleasesFromText(text) {
  const releases = [];
  for (const match of text.matchAll(/^## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})$/gm)) {
    releases.push({ version: match[1], date: match[2] });
  }
  return releases;
}

// The four version sources must name the same release.
export function validateVersionSet({ cargoVersion, changelogLatest, releasesLatest, versionJsonVersion }) {
  const errors = [];
  const values = {
    'Cargo.toml workspace version': cargoVersion,
    'CHANGELOG.md latest release': changelogLatest,
    'machine/releases.json latest': releasesLatest,
    'machine/version.json version': versionJsonVersion,
  };
  for (const [label, value] of Object.entries(values)) {
    if (typeof value !== 'string' || value === '') errors.push(`${label} is missing`);
  }
  const present = Object.entries(values).filter(([, value]) => typeof value === 'string' && value);
  const distinct = new Set(present.map(([, value]) => value));
  if (distinct.size > 1) {
    errors.push(`version mismatch: ${present.map(([label, value]) => `${label}=${value}`).join(', ')}`);
  }
  return errors;
}

// machine/version.json.platform is an object; releases.json.platform is free
// text like "Linux x86_64". They must describe the same platform.
export function validatePlatform(platformObject, releasePlatform) {
  const errors = [];
  if (!platformObject || typeof platformObject !== 'object') {
    return ['machine/version.json: platform must be an object'];
  }
  const haystack = String(releasePlatform ?? '').toLowerCase();
  if (haystack === '') return ['machine/releases.json: the latest release has no platform'];
  for (const key of ['os', 'architecture']) {
    const value = platformObject[key];
    if (typeof value !== 'string' || value.trim() === '') {
      errors.push(`machine/version.json: platform.${key} is missing`);
    } else if (!haystack.includes(value.toLowerCase())) {
      errors.push(
        `platform mismatch: machine/version.json platform.${key}=${JSON.stringify(value)} but releases.json says ${JSON.stringify(releasePlatform)}`,
      );
    }
  }
  return errors;
}

// Aliases used to find a not_provided entry in the prose of a page.
export function notProvidedAliases(entry) {
  const normalized = normalizeText(entry);
  const known = NOT_PROVIDED_VOCABULARY.find((category) => normalizeText(category.id) === normalized);
  return known ? known.aliases : [normalized];
}

function mentionsEntry(text, entry) {
  const haystack = normalizeText(text);
  return notProvidedAliases(entry).some((alias) => haystack.includes(normalizeText(alias)));
}

// Categories stated in a "not provided" clause, limited to the vocabulary.
export function categoriesInText(text) {
  const haystack = normalizeText(text);
  return NOT_PROVIDED_VOCABULARY.filter((category) =>
    category.aliases.some((alias) => haystack.includes(normalizeText(alias))),
  ).map((category) => category.id);
}

// The clause starts on a line that says "not provided" and continues over
// wrapped lines until a blank line or a new Markdown block (heading, list,
// table, quote). Both single-line and wrapped statements are supported.
function notProvidedClause(text) {
  const lines = text.split('\n');
  const clause = [];
  let inClause = false;
  for (const line of lines) {
    if (/not provided|not available|提供していません|未提供/i.test(line)) {
      clause.push(line);
      inClause = true;
      continue;
    }
    if (!inClause) continue;
    if (line.trim() === '' || /^\s*(?:#{1,6} |[-*+] |\d+\. |> |\||:::)/.test(line)) {
      inClause = false;
      continue;
    }
    clause.push(line);
  }
  return clause.join('\n');
}

// releases.json is authoritative. Every entry must appear on both Download
// pages; the release notes may cover a subset, but every category they state
// must be recorded in releases.json.
export function validateNotProvided({ entries, downloadPages, releaseNotes }) {
  const errors = [];
  for (const page of downloadPages) {
    const clause = notProvidedClause(page.text);
    for (const entry of entries) {
      if (!mentionsEntry(clause, entry)) {
        errors.push(`${page.label}: missing not-provided entry ${JSON.stringify(entry)}`);
      }
    }
  }
  const recorded = new Set(entries.map((entry) => normalizeText(entry)));
  const notesCategories = categoriesInText(notProvidedClause(releaseNotes));
  const extras = [];
  for (const category of notesCategories) {
    if (!recorded.has(normalizeText(category))) {
      extras.push(category);
      errors.push(
        `release notes state ${JSON.stringify(category)} as not provided but releases.json does not record it`,
      );
    }
  }
  return { errors, extras };
}

// Scans current-release pages for a concrete version that is not the expected
// one. Changelog pages and explicitly historical lines are exempt.
export function scanStaleVersions({ expectedVersion, files }) {
  const findings = [];
  for (const { file, text } of files) {
    if (/changelog/i.test(file)) continue;
    text.split('\n').forEach((line, index) => {
      if (HISTORICAL_MARKERS.some((marker) => marker.test(line))) return;
      for (const { kind, pattern } of STALE_VERSION_PATTERNS) {
        pattern.lastIndex = 0;
        for (const match of line.matchAll(pattern)) {
          if (match[1] !== expectedVersion) {
            findings.push({
              file,
              line: index + 1,
              kind,
              found: match[1],
              expected: expectedVersion,
              text: line.trim(),
            });
          }
        }
      }
    });
  }
  return findings;
}

export function formatStaleVersion(findings) {
  return findings.map(
    (finding) =>
      `${finding.file}:${finding.line}: stale ${finding.kind} ${finding.found} (expected ${finding.expected}): ${finding.text}`,
  );
}

// Absolute URLs mentioned in free text (Markdown links and bare URLs).
export function absoluteUrlsInText(text) {
  return [...text.matchAll(/https?:\/\/[^\s)>\]]+/g)].map((match) => match[0]);
}

// A line that attributes copyright names the holder on purpose. When the
// local username happens to equal that name it is not a leak, so attribution
// lines are exempt from the username pattern (never from the other patterns).
const ATTRIBUTION_LINE = /^\s*Copyright\b/i;

export function findForbiddenInArtifactText(text, patterns) {
  const withoutAttribution = text
    .split('\n')
    .map((line) => (ATTRIBUTION_LINE.test(line) ? '' : line))
    .join('\n');
  const found = [];
  for (const { label, pattern } of patterns) {
    const haystack = label === 'local username' ? withoutAttribution : text;
    const match = haystack.match(pattern);
    if (match) found.push({ label, match: match[0] });
  }
  return found;
}

function walk(directory) {
  const files = [];
  if (!fs.existsSync(directory)) return files;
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

function readText(file, label, failures) {
  if (!fs.existsSync(file)) {
    failures.push(`${label}: missing (run "pnpm generate:ai")`);
    return null;
  }
  try {
    return decodeUtf8Fatal(fs.readFileSync(file));
  } catch (error) {
    failures.push(`${label}: invalid UTF-8 (${error.message})`);
    return null;
  }
}

function readJson(file, label, failures) {
  const text = readText(file, label, failures);
  if (text === null) return null;
  try {
    return JSON.parse(text);
  } catch (error) {
    failures.push(`${label}: invalid JSON (${error.message})`);
    return null;
  }
}

function requireKeys(object, label, keys, failures) {
  for (const key of keys) if (!(key in object)) failures.push(`${label}: missing required key "${key}"`);
}

// Files the build emits: everything in public/ (copied verbatim) plus one
// index.html per documentation page. dist/ is added when it has been built.
function buildTargets() {
  const targets = new Set();
  if (fs.existsSync(PUBLIC_DIR)) {
    for (const file of walk(PUBLIC_DIR)) targets.add(path.relative(PUBLIC_DIR, file).split(path.sep).join('/'));
  }
  for (const page of walk(DOCS_DIR)) {
    if (!page.endsWith('.md')) continue;
    const slug = path
      .relative(DOCS_DIR, page)
      .split(path.sep)
      .join('/')
      .replace(/\.md$/, '');
    const directory = path.posix.dirname(slug);
    if (path.posix.basename(slug) === 'index') {
      targets.add(directory === '.' ? 'index.html' : `${directory}/index.html`);
    } else {
      targets.add(`${slug}/index.html`);
    }
  }
  if (fs.existsSync(DIST_DIR)) {
    for (const file of walk(DIST_DIR)) targets.add(path.relative(DIST_DIR, file).split(path.sep).join('/'));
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

export function main() {
  const failures = [];

  // Every page participates in the published documentation, so every page must
  // be valid UTF-8, English and Japanese alike.
  const pageFiles = walk(DOCS_DIR).filter((file) => file.endsWith('.md'));
  for (const page of pageFiles) {
    try {
      decodeUtf8Fatal(fs.readFileSync(page));
    } catch (error) {
      failures.push(`${path.relative(WEBSITE_DIR, page)}: invalid UTF-8 (${error.message})`);
    }
  }
  const llms = readText(LLMS_TXT, 'llms.txt', failures);
  if (llms !== null) {
    const lines = llms.split('\n');
    if (!/^# \S/.test(lines[0] ?? '')) failures.push('llms.txt: the first line must be an H1 ("# OpenDumper")');
    if (!lines.some((line) => /^> \S/.test(line))) failures.push('llms.txt: missing the blockquote one-line summary');
    if (!/^## Docs$/m.test(llms)) failures.push('llms.txt: missing the "## Docs" section');
    const targets = buildTargets();
    let siteLinks = 0;
    for (const match of llms.matchAll(/\]\(([^)]+)\)/g)) {
      const raw = match[1].trim();
      let url;
      try {
        url = new URL(raw, SITE_URL);
      } catch {
        failures.push(`llms.txt: invalid link ${JSON.stringify(raw)}`);
        continue;
      }
      if (url.origin !== SITE_ORIGIN) continue;
      siteLinks += 1;
      const result = resolveTarget(url.pathname, targets);
      if (!result.ok) failures.push(`llms.txt: ${raw} does not resolve (${result.reason})`);
    }
    if (siteLinks === 0) failures.push('llms.txt: no site links found');

    // No other host may leak into the index: site and repository only.
    for (const url of absoluteUrlsInText(llms)) {
      const kind = classifyUrl(url);
      if (kind !== 'site' && kind !== 'repository') failures.push(`llms.txt: unexpected URL ${url} (${kind})`);
    }
  }
  const full = readText(LLMS_FULL_TXT, 'llms-full.txt', failures);
  if (full !== null) {
    const sourceUrls = full
      .split('\n')
      .filter((line) => line.startsWith('Source: '))
      .map((line) => line.slice('Source: '.length).trim());
    const englishPages = fs
      .readdirSync(DOCS_DIR, { withFileTypes: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith('.md'))
      .map((entry) => entry.name.slice(0, -'.md'.length));
    for (const slug of englishPages) {
      const url = slug === 'index' ? SITE_URL : `${SITE_URL}${slug}/`;
      if (!sourceUrls.includes(url)) failures.push(`llms-full.txt: missing the English page ${url}`);
    }
    for (const url of sourceUrls) {
      const kind = classifyUrl(url);
      if (kind !== 'site') {
        failures.push(`llms-full.txt: Source URL ${JSON.stringify(url)} is not absolute under ${SITE_URL} (${kind})`);
      }
    }
  }
  const cli = readJson(MACHINE_FILES['cli.json'], 'machine/cli.json', failures);
  if (cli) requireKeys(cli, 'machine/cli.json', ['schema_version', 'cli', 'commands', 'exit_codes'], failures);
  const mcp = readJson(MACHINE_FILES['mcp.json'], 'machine/mcp.json', failures);
  if (mcp) {
    requireKeys(mcp, 'machine/mcp.json', ['schema_version', 'implementation_status', 'transport', 'tools'], failures);
    if (mcp.implementation_status !== 'not_implemented') {
      failures.push('machine/mcp.json: implementation_status must stay "not_implemented"');
    }
  }
  const version = readJson(MACHINE_FILES['version.json'], 'machine/version.json', failures);
  if (version) {
    requireKeys(
      version,
      'machine/version.json',
      ['name', 'version', 'release_date', 'repository', 'website', 'docs', 'platform', 'status'],
      failures,
    );
    if (version.website !== SITE_URL) {
      failures.push(`machine/version.json: website is ${JSON.stringify(version.website)}, expected ${SITE_URL}`);
    }
    failures.push(
      ...requirePrefix([{ field: 'website', value: version.website }], SITE_URL, 'machine/version.json'),
    );
    failures.push(
      ...requirePrefix([{ field: 'repository', value: version.repository }], REPOSITORY_URL, 'machine/version.json'),
    );
    if (version.docs && typeof version.docs === 'object') {
      for (const [field, value] of Object.entries(version.docs)) {
        const kind = classifyUrl(value);
        if (kind !== 'site' && kind !== 'repository') {
          failures.push(
            `machine/version.json: docs.${field} is ${JSON.stringify(value)}, expected a URL under ${SITE_URL} or ${REPOSITORY_URL} (${kind})`,
          );
        }
      }
    } else {
      failures.push('machine/version.json: docs must be an object');
    }
  }
  const releases = readJson(MACHINE_FILES['releases.json'], 'machine/releases.json', failures);
  const curatedReleases = readJson(path.join(DATA_DIR, 'releases.json'), 'src/data/releases.json', failures);
  const cargoText = readText(path.join(REPO_ROOT, 'Cargo.toml'), 'Cargo.toml', failures);
  const cargoVersion = cargoText === null ? null : workspaceVersionFromCargo(cargoText);
  const changelogText = readText(path.join(REPO_ROOT, 'CHANGELOG.md'), 'CHANGELOG.md', failures);
  const changelog = changelogText === null ? [] : changelogReleasesFromText(changelogText);
  if (releases) {
    requireKeys(releases, 'machine/releases.json', ['schema_version', 'latest', 'releases'], failures);
    if (!Array.isArray(releases.releases) || releases.releases.length === 0) {
      failures.push('machine/releases.json: "releases" must be a non-empty array');
    } else {
      for (const entry of releases.releases) {
        requireKeys(
          entry,
          `machine/releases.json: release ${entry.version ?? '?'}`,
          ['version', 'date', 'assets', 'checksums_file', 'notes_url', 'not_provided'],
          failures,
        );
        const known = changelog.find((release) => release.version === entry.version);
        if (!known) {
          failures.push(`machine/releases.json: ${entry.version} is not in CHANGELOG.md`);
        } else if (known.date !== entry.date) {
          failures.push(
            `machine/releases.json: ${entry.version} is dated ${entry.date} but CHANGELOG.md says ${known.date}`,
          );
        }
        failures.push(
          ...requirePrefix(
            [
              { field: `${entry.version} notes_url`, value: entry.notes_url },
              { field: `${entry.version} release_notes`, value: entry.release_notes },
            ],
            REPOSITORY_URL,
            'machine/releases.json',
          ),
        );
        const expectedNotes = `${REPOSITORY_URL}/releases/tag/v${entry.version}`;
        if (entry.notes_url !== expectedNotes) {
          failures.push(
            `machine/releases.json: ${entry.version} notes_url is ${JSON.stringify(entry.notes_url)}, expected ${expectedNotes}`,
          );
        }
        const expectedReleaseNotes = `${REPOSITORY_URL}/blob/main/docs/release-notes-v${entry.version}.md`;
        if (entry.release_notes !== expectedReleaseNotes) {
          failures.push(
            `machine/releases.json: ${entry.version} release_notes is ${JSON.stringify(entry.release_notes)}, expected ${expectedReleaseNotes}`,
          );
        }
      }
      for (const known of changelog) {
        if (!releases.releases.some((entry) => entry.version === known.version)) {
          failures.push(`machine/releases.json: CHANGELOG.md release ${known.version} is missing`);
        }
      }
    }
  }

  // Version consistency: version.json, releases.json, Cargo.toml and CHANGELOG.
  const changelogLatest = changelog[0]?.version ?? null;
  if (version && releases) {
    failures.push(
      ...validateVersionSet({
        cargoVersion,
        changelogLatest,
        releasesLatest: releases.latest,
        versionJsonVersion: version.version,
      }),
    );
    const latestEntry = Array.isArray(releases.releases) ? releases.releases[0] : null;
    if (latestEntry) failures.push(...validatePlatform(version.platform, latestEntry.platform));
  }

  // machine/cli.json and machine/mcp.json must be byte-identical copies.
  for (const [machineFile, sourceFile] of [
    ['cli.json', path.join(DATA_DIR, 'cli.json')],
    ['mcp.json', path.join(DATA_DIR, 'mcp.json')],
  ]) {
    const machinePath = MACHINE_FILES[machineFile];
    if (!fs.existsSync(machinePath) || !fs.existsSync(sourceFile)) {
      failures.push(`machine/${machineFile}: missing for the byte-identity check`);
      continue;
    }
    if (!fs.readFileSync(machinePath).equals(fs.readFileSync(sourceFile))) {
      failures.push(`machine/${machineFile}: not byte-identical to src/data/${machineFile} (run "pnpm generate:ai")`);
    }
  }

  // Release consistency: not_provided against the Download pages and notes.
  if (curatedReleases && Array.isArray(curatedReleases.releases) && curatedReleases.releases[0]) {
    const latest = curatedReleases.releases[0];
    const downloadPages = DOWNLOAD_PAGES.map((page) => {
      const file = path.join(DOCS_DIR, page);
      return {
        label: `src/content/docs/${page}`,
        text: readText(file, `src/content/docs/${page}`, failures) ?? '',
      };
    }).filter((page) => page.text !== '');
    const notesFile = path.join(REPO_ROOT, `docs/release-notes-v${latest.version}.md`);
    const releaseNotes = readText(notesFile, `docs/release-notes-v${latest.version}.md`, failures);
    if (releaseNotes !== null) {
      const result = validateNotProvided({
        entries: latest.not_provided ?? [],
        downloadPages,
        releaseNotes,
      });
      failures.push(...result.errors);
    }
  }

  // Stale versions on the current-release pages.
  const currentPages = CURRENT_RELEASE_PAGES.map((page) => {
    const file = path.join(DOCS_DIR, page);
    return { file: `src/content/docs/${page}`, text: readText(file, `src/content/docs/${page}`, failures) };
  }).filter((page) => page.text !== null);
  if (cargoVersion) {
    failures.push(...formatStaleVersion(scanStaleVersions({ expectedVersion: cargoVersion, files: currentPages })));
  }

  // Forbidden content in every published artifact.
  const artifacts = [LLMS_TXT, LLMS_FULL_TXT, ...Object.values(MACHINE_FILES)]
    .filter((file) => fs.existsSync(file))
    .map((file) => ({
      file: path.relative(WEBSITE_DIR, file),
      text: decodeUtf8Fatal(fs.readFileSync(file)),
    }));
  const patterns = forbiddenPatterns(os.userInfo().username);
  for (const { file, text } of artifacts) {
    for (const { label, match } of findForbiddenInArtifactText(text, patterns)) {
      failures.push(`${file}: contains a ${label}: ${JSON.stringify(match)}`);
    }
  }
  if (failures.length > 0) {
    process.stderr.write(`check:ai failed:\n${failures.map((failure) => `  - ${failure}`).join('\n')}\n`);
    process.exit(1);
  }
  process.stdout.write(
    'check:ai: OK (UTF-8, llms.txt structure and links, llms-full.txt pages and source URLs, 4 machine JSON documents, version/platform consistency, release data, not_provided coverage, current-release versions)\n',
  );
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
