#!/usr/bin/env node
// Validates internal links and assets in the built site (dist/).
//
// External URLs are skipped: this check never touches the network. Absolute
// URLs for the configured site origin are treated as internal and resolved to
// files in dist/.
//
// An empty result is a failure, not a pass: zero HTML files or zero internal
// link occurrences means the build was missing or incomplete (observed during a
// concurrent rebuild), so the check fails closed instead of reporting OK.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { WEBSITE_DIR } from './lib/paths.mjs';

const SITE_ORIGIN = 'https://mao2009.github.io';
const BASE = '/OpenDumper';

function walk(directory, extension) {
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...walk(full, extension));
    } else if (entry.name.endsWith(extension)) {
      files.push(full);
    }
  }
  return files;
}

function pageUrl(distDir, file) {
  const relative = path.relative(distDir, file).split(path.sep).join('/');
  if (relative === 'index.html') {
    return `${BASE}/`;
  }
  if (relative.endsWith('/index.html')) {
    return `${BASE}/${relative.slice(0, -'index.html'.length)}`;
  }
  return `${BASE}/${relative}`;
}

function resolveTarget(distDir, pathname) {
  if (!pathname.startsWith(`${BASE}/`) && pathname !== BASE) {
    return null;
  }
  let relative = pathname.slice(BASE.length).replace(/^\/+/, '');
  if (relative === '') {
    relative = 'index.html';
  }
  let target = path.join(distDir, relative);
  if (relative.endsWith('/')) {
    target = path.join(target, 'index.html');
  } else if (!path.extname(target)) {
    target = path.join(target, 'index.html');
  }
  return target;
}

// Pure summary rule: a run with no HTML or no internal link is a failure.
export function countFailures({ htmlFiles, occurrences }) {
  const failures = [];
  if (htmlFiles === 0) {
    failures.push('no HTML files found in dist/; the build is missing or incomplete');
  }
  if (occurrences === 0) {
    failures.push('no internal link occurrences found; the build is missing or incomplete');
  }
  return failures;
}

export function checkLinks(distDir) {
  if (!fs.existsSync(distDir)) {
    return {
      failures: [`${distDir} not found; run "pnpm build" first`],
      occurrences: 0,
      checked: 0,
      external: 0,
      htmlFiles: 0,
    };
  }
  const failures = [];
  const checked = new Set();
  let external = 0;
  let occurrences = 0;
  const htmlFiles = walk(distDir, '.html');

  for (const file of htmlFiles) {
    const html = fs.readFileSync(file, 'utf8');
    const display = path.relative(distDir, file).split(path.sep).join('/');
    for (const match of html.matchAll(/<(a|img|script|link)\b([^>]*)>/g)) {
      const tag = match[1];
      const attributes = match[2];
      if (tag === 'link') {
        const rel = attributes.match(/rel="([^"]*)"/)?.[1] ?? '';
        // Canonical/hreflang metadata is not a navigational link. The 404 page
        // legitimately points its canonical URL at a page that is not emitted.
        if (rel === 'canonical' || rel === 'alternate') {
          continue;
        }
      }
      const attribute = tag === 'a' || tag === 'link' ? 'href' : 'src';
      const value = attributes.match(new RegExp(`(?:^|\\s)${attribute}="([^"]*)"`))?.[1];
      if (value === undefined) {
        continue;
      }
      const raw = value.replace(/&amp;/g, '&').trim();
      if (
        raw === '' ||
        raw.startsWith('#') ||
        raw.startsWith('mailto:') ||
        raw.startsWith('javascript:') ||
        raw.startsWith('data:')
      ) {
        continue;
      }
      let url;
      try {
        url = new URL(raw, `${SITE_ORIGIN}${pageUrl(distDir, file)}`);
      } catch {
        continue;
      }
      if (url.origin !== SITE_ORIGIN) {
        external += 1;
        continue;
      }
      occurrences += 1;
      const pathname = decodeURIComponent(url.pathname);
      const target = resolveTarget(distDir, pathname);
      if (target === null) {
        failures.push(`${display}: ${raw} points outside ${BASE}`);
        continue;
      }
      if (!fs.existsSync(target) || !fs.statSync(target).isFile()) {
        failures.push(`${display}: ${raw} -> missing ${path.relative(distDir, target)}`);
        continue;
      }
      checked.add(target);
    }
  }

  failures.push(...countFailures({ htmlFiles: htmlFiles.length, occurrences }));
  return { failures, occurrences, checked: checked.size, external, htmlFiles: htmlFiles.length };
}

function main() {
  const distDir = path.join(WEBSITE_DIR, 'dist');
  if (!fs.existsSync(distDir)) {
    process.stderr.write('check:links: dist/ not found; run "pnpm build" first\n');
    process.exit(1);
  }
  const { failures, occurrences, checked, external, htmlFiles } = checkLinks(distDir);
  if (failures.length > 0) {
    process.stderr.write(
      `check:links failed (${failures.length}):\n${failures.map((f) => `  - ${f}`).join('\n')}\n`,
    );
    process.exit(1);
  }
  process.stdout.write(
    `check:links: OK (${htmlFiles} HTML files, ${occurrences} internal link occurrences, ${checked} unique targets, ${external} external links skipped)\n`,
  );
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
