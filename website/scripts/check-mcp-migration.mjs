#!/usr/bin/env node
// Guards the MCP migration state.
//
// MCP is not implemented in v0.1.0. As long as that is true, the CLI, the
// generated data and the design document must all say so. When MCP starts to
// be implemented, this check fails on purpose so the whole chain is updated
// together instead of drifting.

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

import { parseHelp } from './lib/cli.mjs';
import { parseStatusNote } from './lib/mcp.mjs';
import { CLI_BINARY, CLI_STATUS_FILE, GENERATED_FILES, REPO_ROOT } from './lib/paths.mjs';

const TIMEOUT_MS = 10_000;

const MCP_DOC = path.join(REPO_ROOT, 'docs/mcp.md');

const MIGRATION_FILES = [
  'website/scripts/lib/mcp.mjs',
  'website/scripts/check-machine.mjs',
  'website/scripts/lib/render.mjs',
  'website/scripts/lib/labels.mjs',
  'docs/mcp.md',
  'website/src/data/cli-status.json',
  'the future MCP schema source',
];

export function migrationMessage(problems) {
  return (
    'MCP migration state changed:\n' +
    `${problems.map((problem) => `  - ${problem}`).join('\n')}\n` +
    'Update these together:\n' +
    `${MIGRATION_FILES.map((file) => `  - ${file}`).join('\n')}`
  );
}

/**
 * Validate the checked-in MCP documents against the live CLI observations.
 *
 * `mcpHelpCommands` is the list of `opendumper mcp --help` subcommands with
 * clap's generated `help` command removed.
 */
export function validateMcpMigration({
  mcp,
  statuses,
  statusNote,
  mcpServe,
  mcpHelpCommands,
}) {
  const problems = [];
  if (mcp.implementation_status !== 'not_implemented') {
    problems.push(
      `mcp.json implementation_status is ${JSON.stringify(mcp.implementation_status)}, expected "not_implemented"`,
    );
  }
  for (const tool of mcp.tools ?? []) {
    if (tool.availability !== 'proposed') {
      problems.push(`mcp.json tool ${tool.name} availability is ${JSON.stringify(tool.availability)}, expected "proposed"`);
    }
    if (tool.schema !== null) {
      problems.push(`mcp.json tool ${tool.name} publishes a schema; no MCP schema exists yet`);
    }
  }
  if (statuses['opendumper mcp serve']?.status !== 'not_implemented') {
    problems.push(
      `cli-status.json "opendumper mcp serve" is ${JSON.stringify(statuses['opendumper mcp serve']?.status)}, expected "not_implemented"`,
    );
  }
  if (!statusNote || !/未実装|Phase 0/.test(statusNote)) {
    problems.push(
      `docs/mcp.md status note ${JSON.stringify(statusNote)} no longer says 未実装/Phase 0`,
    );
  }
  if (mcpServe.exitCode !== 3 || mcpServe.code !== 'NOT_IMPLEMENTED') {
    problems.push(
      `opendumper --json mcp serve returned exit ${mcpServe.exitCode} ${JSON.stringify(mcpServe.code)}, expected exit 3 NOT_IMPLEMENTED`,
    );
  }
  if (mcpHelpCommands.join(',') !== 'serve') {
    problems.push(
      `opendumper mcp --help lists ${JSON.stringify(mcpHelpCommands)}, expected only ["serve"]`,
    );
  }
  if (problems.length > 0) {
    throw new Error(migrationMessage(problems));
  }
}

function run(binary, args) {
  const result = spawnSync(binary, args, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: TIMEOUT_MS,
    maxBuffer: 1024 * 1024,
  });
  if (result.error) {
    const reason = result.error.code === 'ETIMEDOUT' ? 'timed out' : result.error.message;
    throw new Error(`${binary} ${args.join(' ')} ${reason}; review the MCP migration state`);
  }
  return result;
}

function main() {
  if (!fs.existsSync(CLI_BINARY)) {
    process.stderr.write(
      `check:mcp-migration: ${CLI_BINARY} is missing; build it first (cargo build -p opendumper-cli)\n`,
    );
    process.exit(1);
  }
  const mcp = JSON.parse(fs.readFileSync(GENERATED_FILES.mcp, 'utf8'));
  const statuses = JSON.parse(fs.readFileSync(CLI_STATUS_FILE, 'utf8')).statuses;
  const statusNote = parseStatusNote(fs.readFileSync(MCP_DOC, 'utf8'));

  const serve = run(CLI_BINARY, ['--json', 'mcp', 'serve']);
  let code = null;
  try {
    code = JSON.parse(serve.stdout)?.error?.code ?? null;
  } catch {
    process.stderr.write(
      `check:mcp-migration failed:\n${migrationMessage([
        `opendumper --json mcp serve did not return a JSON document: ${serve.stdout}`,
      ])}\n`,
    );
    process.exit(1);
  }

  const help = run(CLI_BINARY, ['mcp', '--help']);
  const mcpHelpCommands = parseHelp(help.stdout)
    .commands.map((command) => command.name)
    .filter((name) => name !== 'help');

  try {
    validateMcpMigration({
      mcp,
      statuses,
      statusNote,
      mcpServe: { exitCode: serve.status, code },
      mcpHelpCommands,
    });
  } catch (error) {
    process.stderr.write(`check:mcp-migration failed:\n${error.message}\n`);
    process.exit(1);
  }

  process.stdout.write(
    `check:mcp-migration: OK (mcp serve exit ${serve.status} ${code}; ` +
      `subcommands: ${mcpHelpCommands.join(', ')}; ${mcp.tools.length} proposed tools)\n`,
  );
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main();
}
