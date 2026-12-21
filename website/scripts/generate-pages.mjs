#!/usr/bin/env node
// Renders the CLI and MCP reference pages from the checked-in JSON data.
//
// Unlike `generate.mjs`, this step never builds or runs the Rust CLI, so it
// works from a clean checkout with only Node.js and pnpm installed. The JSON it
// reads is produced by `pnpm generate` and verified by `pnpm verify:docs`.
//
// Usage: node scripts/generate-pages.mjs
//
// Output is deterministic: the same JSON always renders byte-identical pages.

import fs from 'node:fs';
import path from 'node:path';

import { CLI_STATUS_FILE, GENERATED_FILES } from './lib/paths.mjs';
import { renderCliPage, renderMcpPage } from './lib/render.mjs';

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

const cli = readJson(GENERATED_FILES.cli);
const mcp = readJson(GENERATED_FILES.mcp);
const statusDocument = readJson(CLI_STATUS_FILE);
const knownUnimplemented = statusDocument.known_unimplemented ?? [];

const outputs = new Map([
  [
    GENERATED_FILES.cliPage,
    renderCliPage({ cli, statuses: statusDocument.statuses, knownUnimplemented, locale: 'en' }),
  ],
  [
    GENERATED_FILES.cliPageJa,
    renderCliPage({ cli, statuses: statusDocument.statuses, knownUnimplemented, locale: 'ja' }),
  ],
  [GENERATED_FILES.mcpPage, renderMcpPage({ mcp, locale: 'en' })],
  [GENERATED_FILES.mcpPageJa, renderMcpPage({ mcp, locale: 'ja' })],
]);

for (const [file, content] of outputs) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, content);
}

process.stdout.write(`generate:pages: wrote ${outputs.size} files from src/data JSON\n`);
