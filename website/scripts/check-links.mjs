#!/usr/bin/env node
// Validates internal links and assets in the built site (dist/).
//
// External URLs are skipped: this check never touches the network. Absolute
// URLs for the configured site origin are treated as internal and resolved to
// files in dist/.

import fs from 'node:fs';
import path from 'node:path';

import { WEBSITE_DIR } from './lib/paths.mjs';

const DIST_DIR = path.join(WEBSITE_DIR, 'dist');
const SITE_ORIGIN = 'https://mao2009.github.io';
const BASE = '/OpenDumper';

if (!fs.existsSync(DIST_DIR)) {
  process.stderr.write('check:links: dist/ not found; run "pnpm build" first\n');
  process.exit(1);
}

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

function pageUrl(file) {
  const relative = path.relative(DIST_DIR, file).split(path.sep).join('/');
  if (relative === 'index.html') {
    return `${BASE}/`;
  }
  if (relative.endsWith('/index.html')) {
    return `${BASE}/${relative.slice(0, -'index.html'.length)}`;
  }
  return `${BASE}/${relative}`;
}

function resolveTarget(pathname) {
  if (!pathname.startsWith(`${BASE}/`) && pathname !== BASE) {
    return null;
  }
  let relative = pathname.slice(BASE.length).replace(/^\/+/, '');
  if (relative === '') {
    relative = 'index.html';
  }
  let target = path.join(DIST_DIR, relative);
  if (relative.endsWith('/')) {
    target = path.join(target, 'index.html');
  } else if (!path.extname(target)) {
    target = path.join(target, 'index.html');
  }
  return target;
}

const failures = [];
const checked = new Set();
let external = 0;
let occurrences = 0;

for (const file of walk(DIST_DIR, '.html')) {
  const html = fs.readFileSync(file, 'utf8');
  const display = path.relative(DIST_DIR, file).split(path.sep).join('/');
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
      url = new URL(raw, `${SITE_ORIGIN}${pageUrl(file)}`);
    } catch {
      continue;
    }
    if (url.origin !== SITE_ORIGIN) {
      external += 1;
      continue;
    }
    occurrences += 1;
    const pathname = decodeURIComponent(url.pathname);
    const target = resolveTarget(pathname);
    if (target === null) {
      failures.push(`${display}: ${raw} points outside ${BASE}`);
      continue;
    }
    if (!fs.existsSync(target) || !fs.statSync(target).isFile()) {
      failures.push(`${display}: ${raw} -> missing ${path.relative(DIST_DIR, target)}`);
      continue;
    }
    checked.add(target);
  }
}

if (failures.length > 0) {
  process.stderr.write(
    `check:links failed (${failures.length}):\n${failures.map((f) => `  - ${f}`).join('\n')}\n`,
  );
  process.exit(1);
}

process.stdout.write(
  `check:links: OK (${occurrences} internal link occurrences, ${checked.size} unique targets, ${external} external links skipped)\n`,
);
