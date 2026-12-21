#!/usr/bin/env node
// Verifies that the Rust-free generators are deterministic: it hashes every
// generated output, re-runs `generate-pages.mjs` and `generate-ai.mjs`, hashes
// again and fails on any difference.
//
// It needs Node.js only (no Rust toolchain) and rewrites only the generated
// outputs listed in website/.gitignore. Run it after `pnpm generate:pages` and
// `pnpm generate:ai`, or standalone: if an output is missing it generates once
// to establish the baseline before comparing.
//
// Usage: node scripts/check-determinism.mjs

import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { GENERATED_FILES, WEBSITE_DIR } from './lib/paths.mjs';

const PUBLIC_DIR = path.join(WEBSITE_DIR, 'public');
const MACHINE_DIR = path.join(PUBLIC_DIR, 'machine');

// The 4 reference Markdown pages, the two llms files and the 4 machine JSON
// documents. Every file is hashed individually.
export const GENERATED_OUTPUTS = [
  GENERATED_FILES.cliPage,
  GENERATED_FILES.cliPageJa,
  GENERATED_FILES.mcpPage,
  GENERATED_FILES.mcpPageJa,
  path.join(PUBLIC_DIR, 'llms.txt'),
  path.join(PUBLIC_DIR, 'llms-full.txt'),
  path.join(MACHINE_DIR, 'cli.json'),
  path.join(MACHINE_DIR, 'mcp.json'),
  path.join(MACHINE_DIR, 'version.json'),
  path.join(MACHINE_DIR, 'releases.json'),
];

export const GENERATOR_SCRIPTS = ['generate-pages.mjs', 'generate-ai.mjs'];

export function hashFile(file) {
  if (!fs.existsSync(file)) {
    return null;
  }
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}

export function snapshot(files) {
  return new Map(files.map((file) => [file, hashFile(file)]));
}

// Compares two snapshots. A file without a baseline only has to appear; a file
// with a baseline must keep exactly the same hash.
export function compareSnapshots(before, after) {
  const differences = [];
  for (const [file, beforeHash] of before) {
    const afterHash = after.get(file);
    if (beforeHash === null) {
      if (afterHash === null) {
        differences.push(`${file}: still missing after generation`);
      }
      continue;
    }
    if (afterHash === null) {
      differences.push(`${file}: removed by generation`);
    } else if (afterHash !== beforeHash) {
      differences.push(
        `${file}: changed (${beforeHash.slice(0, 12)} -> ${afterHash.slice(0, 12)})`,
      );
    }
  }
  return differences;
}

export function runGenerators(cwd = WEBSITE_DIR) {
  for (const script of GENERATOR_SCRIPTS) {
    execFileSync(process.execPath, [path.join(cwd, 'scripts', script)], {
      cwd,
      stdio: 'pipe',
    });
  }
}

export function main() {
  const websiteDir = WEBSITE_DIR;
  const files = GENERATED_OUTPUTS;
  if (files.some((file) => !fs.existsSync(file))) {
    runGenerators(websiteDir);
  }
  const before = snapshot(files);
  runGenerators(websiteDir);
  const after = snapshot(files);
  const differences = compareSnapshots(before, after);
  if (differences.length > 0) {
    process.stderr.write(
      `check:determinism failed: regenerating changed ${differences.length} file(s)\n${differences
        .map((difference) => `  - ${difference}`)
        .join('\n')}\n`,
    );
    process.exit(1);
  }
  process.stdout.write(
    `check:determinism: OK (${files.length} generated files are byte-identical after regeneration)\n`,
  );
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
