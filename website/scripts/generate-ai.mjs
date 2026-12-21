#!/usr/bin/env node
// Generates the AI-first documentation of the website:
//
//   public/llms.txt              concise, link-rich index for AI agents
//   public/llms-full.txt         every English documentation page in one file
//   public/install.sh            copy of the repository installer
//   public/machine/cli.json      copy of src/data/cli.json
//   public/machine/mcp.json      copy of src/data/mcp.json
//   public/machine/version.json  version, release date, URLs, platform and status
//   public/machine/releases.json curated release metadata, validated
//
// Usage: node scripts/generate-ai.mjs
//
// Every input is a repository file: there is no network access, and the output
// contains no timestamp, username or absolute path, so repeated runs on the same
// inputs are byte-identical.

import fs from 'node:fs';
import path from 'node:path';

import { DATA_DIR, DOCS_DIR, REPO_ROOT, WEBSITE_DIR } from './lib/paths.mjs';

const PUBLIC_DIR = path.join(WEBSITE_DIR, 'public');
const MACHINE_DIR = path.join(PUBLIC_DIR, 'machine');

const SITE_ORIGIN = 'https://mao2009.github.io';
const BASE_PATH = '/OpenDumper';
const SITE_URL = `${SITE_ORIGIN}${BASE_PATH}/`;
const REPOSITORY_URL = 'https://github.com/mao2009/OpenDumper';

const OUTPUT_FILES = {
  llmsTxt: path.join(PUBLIC_DIR, 'llms.txt'),
  llmsFullTxt: path.join(PUBLIC_DIR, 'llms-full.txt'),
  installSh: path.join(PUBLIC_DIR, 'install.sh'),
  machineCli: path.join(MACHINE_DIR, 'cli.json'),
  machineMcp: path.join(MACHINE_DIR, 'mcp.json'),
  machineVersion: path.join(MACHINE_DIR, 'version.json'),
  machineReleases: path.join(MACHINE_DIR, 'releases.json'),
};

// Order of the English pages in llms.txt and llms-full.txt. Pages that are not
// listed here are appended alphabetically, so a new page is never dropped.
const DOC_ORDER = [
  'index',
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

const DOC_DESCRIPTIONS = {
  index: 'Overview, current status and quick start.',
  download: 'v0.1.0 release assets and the verified install procedure.',
  install:
    'One-command installer: options, update, uninstall, dependencies and troubleshooting.',
  'getting-started':
    'Install, check the drive, dump a disc, inspect an image and troubleshoot.',
  'cli-reference': 'Every command and option, with implementation status.',
  'mcp-reference': 'Proposed MCP tools. The MCP server is not implemented.',
  'supported-formats': 'Media, platforms, output formats and audio handling.',
  compatibility: 'Verified platforms, drives, quality states and known limitations.',
  architecture: 'Crate layout, dependency direction and design principles.',
  roadmap: 'Planned work. Plans are not commitments.',
  changelog: 'Released versions and their changes.',
  contributing: 'Build, test, review and merge rules.',
  license: 'MIT license and third-party components.',
};

// Strict UTF-8: invalid bytes fail the generation instead of silently
// becoming U+FFFD in a published artifact.
function readTextFatal(file) {
  return new TextDecoder('utf-8', { fatal: true }).decode(fs.readFileSync(file));
}

function readJson(file) {
  return JSON.parse(readTextFatal(file));
}

function pageUrl(slug) {
  return slug === 'index' ? SITE_URL : `${SITE_URL}${slug}/`;
}

function japanesePageUrl(slug) {
  return slug === 'index' ? `${SITE_URL}ja/` : `${SITE_URL}ja/${slug}/`;
}

function englishPageSlugs() {
  const slugs = fs
    .readdirSync(DOCS_DIR, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith('.md'))
    .map((entry) => entry.name.slice(0, -'.md'.length));
  const ordered = DOC_ORDER.filter((slug) => slugs.includes(slug));
  const rest = slugs.filter((slug) => !ordered.includes(slug)).sort();
  return [...ordered, ...rest];
}

function readPage(slug) {
  const file = path.join(DOCS_DIR, `${slug}.md`);
  const text = readTextFatal(file);
  const frontmatter = text.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?/);
  const fields = frontmatter ? frontmatter[1] : '';
  const body = (frontmatter ? text.slice(frontmatter[0].length) : text).trim();
  const rawTitle = fields.match(/^title:\s*(.+)$/m)?.[1] ?? slug;
  const title = rawTitle.trim().replace(/^"(.*)"$/, '$1');
  return { slug, title, body, url: pageUrl(slug) };
}

// Relative site links in the documentation become absolute site URLs so the
// concatenated file stays readable outside the website.
function absolutizeLinks(markdown) {
  return markdown.replaceAll(`](${BASE_PATH}/`, `](${SITE_URL}`);
}

function workspaceVersion() {
  const text = readTextFatal(path.join(REPO_ROOT, 'Cargo.toml'));
  const section = text.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/)?.[1] ?? '';
  const version = section.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  if (!version) throw new Error('Cargo.toml: [workspace.package] version not found');
  return version;
}

function changelogReleases() {
  const text = readTextFatal(path.join(REPO_ROOT, 'CHANGELOG.md'));
  const releases = [];
  for (const match of text.matchAll(/^## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})$/gm)) {
    releases.push({ version: match[1], date: match[2] });
  }
  if (releases.length === 0) throw new Error('CHANGELOG.md: no "## [version] - date" release heading found');
  return releases;
}

function readReleaseNotes(version) {
  const file = path.join(REPO_ROOT, `docs/release-notes-v${version}.md`);
  if (!fs.existsSync(file)) {
    throw new Error(`releases.json: release notes not found at docs/release-notes-v${version}.md`);
  }
  return readTextFatal(file);
}

function validateReleases(curated, changelog) {
  if (curated.schema_version !== 1) throw new Error('src/data/releases.json: unsupported schema_version');
  if (!Array.isArray(curated.releases) || curated.releases.length === 0) {
    throw new Error('src/data/releases.json: "releases" must be a non-empty array');
  }
  for (const entry of curated.releases) {
    const known = changelog.find((release) => release.version === entry.version);
    if (!known) throw new Error(`releases.json: ${entry.version} is not in CHANGELOG.md`);
    if (known.date !== entry.date) {
      throw new Error(`releases.json: ${entry.version} is dated ${entry.date} but CHANGELOG.md says ${known.date}`);
    }
    if (entry.tag !== `v${entry.version}`) {
      throw new Error(`releases.json: ${entry.version} tag must be v${entry.version}`);
    }
    if (entry.notes_url !== `${REPOSITORY_URL}/releases/tag/v${entry.version}`) {
      throw new Error(`releases.json: ${entry.version} has an unexpected notes_url`);
    }
    if (entry.release_notes !== `${REPOSITORY_URL}/blob/main/docs/release-notes-v${entry.version}.md`) {
      throw new Error(`releases.json: ${entry.version} has an unexpected release_notes URL`);
    }
    if (!Array.isArray(entry.assets) || entry.assets.length === 0) {
      throw new Error(`releases.json: ${entry.version} has no assets`);
    }
    if (!entry.assets.includes(entry.checksums_file)) {
      throw new Error(`releases.json: ${entry.version} checksums_file is not one of its assets`);
    }
    const notes = readReleaseNotes(entry.version);
    for (const asset of entry.assets) {
      if (!notes.includes(asset)) {
        throw new Error(`releases.json: ${entry.version} asset ${asset} is not mentioned in the release notes`);
      }
    }
    for (const token of ['deb', 'rpm', 'signatures', 'SBOM']) {
      if (!entry.not_provided.some((item) => item.toLowerCase().includes(token.toLowerCase()))) {
        throw new Error(`releases.json: ${entry.version} must record "${token}" as not provided`);
      }
      if (!notes.includes(token)) {
        throw new Error(`releases.json: ${entry.version} marks "${token}" not provided but the release notes do not`);
      }
    }
  }
}

function renderLlmsTxt({ version, releaseDate, latestRelease }) {
  const pages = englishPageSlugs().map(readPage);
  const docs = pages.map((page) => `- [${page.title}](${page.url}): ${DOC_DESCRIPTIONS[page.slug] ?? ''}`.trimEnd());
  const lines = [
    '# OpenDumper',
    '',
    '> Open-source, AI-ready optical disc preservation tool for retro game media, built on cdrdao.',
    '',
    `OpenDumper v${version} is a Linux x86_64 command-line tool that dumps CD-family media`,
    '(CD-ROM, CD-DA and Mixed Mode CD) to TOC/BIN or validated CUE/BIN. This is the',
    `official documentation site: ${SITE_URL} (English) and ${SITE_URL}ja/ (Japanese, 日本語).`,
    '',
    `Status: v${version}, released ${releaseDate}, Linux x86_64 only (glibc 2.39 or newer`,
    'for the prebuilt binary). Dump quality reaches READ_COMPLETE, which is not VERIFIED.',
    '',
    'Not implemented in v0.1.0: the MCP server (`opendumper mcp serve` returns',
    'NOT_IMPLEMENTED), CHD output, `verify` and `convert`, and the GUI.',
    '',
    '## Docs',
    '',
    ...docs,
    `- [Japanese documentation (日本語)](${japanesePageUrl('index')}): The same pages in Japanese.`,
    '',
    '## Machine-readable',
    '',
    `- [llms-full.txt](${SITE_URL}llms-full.txt): All English documentation pages in one Markdown file.`,
    `- [install.sh](${SITE_URL}install.sh): POSIX shell installer for Linux x86_64 (review it before running).`,
    `- [cli.json](${SITE_URL}machine/cli.json): CLI commands, arguments, options and exit codes as JSON.`,
    `- [mcp.json](${SITE_URL}machine/mcp.json): Proposed MCP tools and transport notes; the server is not implemented.`,
    `- [version.json](${SITE_URL}machine/version.json): Current version, release date, platform and status.`,
    `- [releases.json](${SITE_URL}machine/releases.json): Release metadata, assets and checksums file.`,
    '',
    '## Optional',
    '',
    `- [GitHub repository](${REPOSITORY_URL}): Source code, issues and pull requests.`,
    `- [GitHub Releases](${REPOSITORY_URL}/releases): Release assets and notes.`,
    `- [v${version} release notes](${latestRelease.release_notes}): Full release statement.`,
    `- [MVP usage and acceptance](${REPOSITORY_URL}/blob/main/docs/mvp.md): Usage, constraints and acceptance results.`,
    `- [はじめに (Japanese Getting Started)](${japanesePageUrl('getting-started')}): Japanese install and usage guide.`,
    `- [CLI リファレンス (Japanese CLI Reference)](${japanesePageUrl('cli-reference')}): Japanese command reference.`,
    '',
  ];
  return lines.join('\n');
}

function renderLlmsFullTxt() {
  const pages = englishPageSlugs().map(readPage);
  const header = [
    '# OpenDumper documentation (full)',
    '',
    '> All English documentation pages of OpenDumper, concatenated for AI agents.',
    '',
    `Source index: ${SITE_URL}llms.txt`,
    `Website: ${SITE_URL}`,
    `Repository: ${REPOSITORY_URL}`,
    '',
    `Pages: ${pages.length} English pages. Japanese pages are available under ${SITE_URL}ja/.`,
  ].join('\n');
  const sections = pages.map((page) =>
    ['---', '', `# ${page.title}`, '', `Source: ${page.url}`, '', absolutizeLinks(page.body)].join('\n'),
  );
  return `${header}\n\n${sections.join('\n\n')}\n`;
}

function buildVersionDocument({ version, releaseDate, latestRelease }) {
  return {
    schema_version: 1,
    generator: 'website/scripts/generate-ai.mjs',
    name: 'OpenDumper',
    version,
    release_date: releaseDate,
    repository: REPOSITORY_URL,
    website: SITE_URL,
    docs: {
      llms_txt: `${SITE_URL}llms.txt`,
      llms_full_txt: `${SITE_URL}llms-full.txt`,
      getting_started: pageUrl('getting-started'),
      cli_reference: pageUrl('cli-reference'),
      mcp_reference: pageUrl('mcp-reference'),
      supported_formats: pageUrl('supported-formats'),
      compatibility: pageUrl('compatibility'),
      architecture: pageUrl('architecture'),
      release_notes: latestRelease.release_notes,
    },
    platform: {
      os: 'Linux',
      architecture: 'x86_64',
      glibc: '2.39 or newer for the prebuilt binary',
      note: 'Windows and macOS are not supported in v0.1.0.',
    },
    status: {
      summary: `v${version} MVP: Linux x86_64 CLI that dumps CD-family media through cdrdao to TOC/BIN or validated CUE/BIN.`,
      quality: 'READ_COMPLETE (not VERIFIED)',
      implemented: [
        'dump --format bin-toc',
        'dump --format bin-cue',
        'inspect --input',
        'doctor',
        'drives',
        '--json output',
      ],
      not_implemented: [
        'identify',
        'plan',
        'status',
        'cancel',
        'resume',
        'verify',
        'compare',
        'convert',
        'report',
        'MCP server',
        'CHD output',
      ],
      gui: 'not decided, not started',
    },
  };
}

function buildReleasesDocument(curated, latestVersion) {
  return {
    schema_version: 1,
    generator: 'website/scripts/generate-ai.mjs',
    source: 'website/src/data/releases.json, curated from CHANGELOG.md and the release notes',
    latest: latestVersion,
    releases: curated.releases,
  };
}

function copiedJson(file) {
  const text = readTextFatal(file);
  JSON.parse(text);
  return text.endsWith('\n') ? text : `${text}\n`;
}

function main() {
  const version = workspaceVersion();
  const changelog = changelogReleases();
  if (changelog[0].version !== version) {
    throw new Error(
      `Cargo.toml version ${version} does not match the latest CHANGELOG.md release ${changelog[0].version}`,
    );
  }
  const releaseDate = changelog[0].date;
  const curated = readJson(path.join(DATA_DIR, 'releases.json'));
  validateReleases(curated, changelog);
  const latestRelease = curated.releases[0];
  const outputs = new Map([
    [OUTPUT_FILES.llmsTxt, renderLlmsTxt({ version, releaseDate, latestRelease })],
    [OUTPUT_FILES.llmsFullTxt, renderLlmsFullTxt()],
    [OUTPUT_FILES.installSh, readTextFatal(path.join(REPO_ROOT, 'install.sh'))],
    [OUTPUT_FILES.machineCli, copiedJson(path.join(DATA_DIR, 'cli.json'))],
    [OUTPUT_FILES.machineMcp, copiedJson(path.join(DATA_DIR, 'mcp.json'))],
    [
      OUTPUT_FILES.machineVersion,
      `${JSON.stringify(buildVersionDocument({ version, releaseDate, latestRelease }), null, 2)}\n`,
    ],
    [
      OUTPUT_FILES.machineReleases,
      `${JSON.stringify(buildReleasesDocument(curated, latestRelease.version), null, 2)}\n`,
    ],
  ]);
  for (const [file, content] of outputs) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
  }
  process.stdout.write(
    `generate:ai: wrote ${outputs.size} files (llms.txt, llms-full.txt, install.sh, 4 machine JSON documents)\n`,
  );
}

main();
