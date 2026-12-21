#!/usr/bin/env node
// Checks that every English docs page has a Japanese counterpart and that all
// pages carry non-empty title/description frontmatter.

import fs from 'node:fs';
import path from 'node:path';

import { DOCS_DIR } from './lib/paths.mjs';

function walk(directory) {
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === 'ja') {
        continue;
      }
      files.push(...walk(full));
    } else if (entry.name.endsWith('.md')) {
      files.push(full);
    }
  }
  return files;
}

function frontmatter(file) {
  const text = fs.readFileSync(file, 'utf8');
  const match = text.match(/^---\n([\s\S]*?)\n---/);
  if (!match) {
    return null;
  }
  const fields = {};
  for (const line of match[1].split('\n')) {
    const field = line.match(/^([A-Za-z_]+):\s*(.*)$/);
    if (field) {
      fields[field[1]] = field[2].trim().replace(/^"(.*)"$/, '$1');
    }
  }
  return fields;
}

const failures = [];
const englishPages = walk(DOCS_DIR);
let japaneseCount = 0;

for (const english of englishPages) {
  const relative = path.relative(DOCS_DIR, english);
  const japanese = path.join(DOCS_DIR, 'ja', relative);
  if (!fs.existsSync(japanese)) {
    failures.push(`missing Japanese page: ja/${relative.split(path.sep).join('/')}`);
  } else {
    japaneseCount += 1;
  }
}

const japaneseDir = path.join(DOCS_DIR, 'ja');
function walkJapanese(directory) {
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...walkJapanese(full));
    } else if (entry.name.endsWith('.md')) {
      files.push(full);
    }
  }
  return files;
}
for (const japanese of walkJapanese(japaneseDir)) {
  const relative = path.relative(japaneseDir, japanese);
  const english = path.join(DOCS_DIR, relative);
  if (!fs.existsSync(english)) {
    failures.push(`Japanese page has no English counterpart: ja/${relative.split(path.sep).join('/')}`);
  }
}

for (const page of [...englishPages, ...walkJapanese(japaneseDir)]) {
  const fields = frontmatter(page);
  const display = path.relative(DOCS_DIR, page).split(path.sep).join('/');
  if (!fields) {
    failures.push(`${display}: missing frontmatter`);
    continue;
  }
  for (const required of ['title', 'description']) {
    if (!fields[required]) {
      failures.push(`${display}: missing "${required}" frontmatter`);
    }
  }
}

if (failures.length > 0) {
  process.stderr.write(`check:i18n failed:\n${failures.map((f) => `  - ${f}`).join('\n')}\n`);
  process.exit(1);
}

process.stdout.write(
  `check:i18n: OK (${englishPages.length} English pages, ${japaneseCount} Japanese pages)\n`,
);
