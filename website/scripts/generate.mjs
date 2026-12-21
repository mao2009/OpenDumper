#!/usr/bin/env node
// Regenerates the CLI/MCP reference data and pages.
//
// Usage:
//   node scripts/generate.mjs          write the generated files
//   node scripts/generate.mjs --check  compare against the checked-in files
//
// The CLI is always rebuilt from source, so the reference cannot drift from the
// implementation without this command (and `pnpm verify:docs`) noticing.

import fs from 'node:fs';
import path from 'node:path';

import { assertNoHiddenOrAliasedCommands, buildCli, collectCliData } from './lib/cli.mjs';
import { readExitCodeContract } from './lib/exit-codes.mjs';
import { collectMcpData } from './lib/mcp.mjs';
import { renderCliPage, renderMcpPage } from './lib/render.mjs';
import { CLI_STATUS_FILE, GENERATED_FILES, REPO_ROOT } from './lib/paths.mjs';

const ALLOWED_STATUSES = new Set(['implemented', 'partial', 'not_implemented']);
const ARGUMENT_KEYS = [
  'name',
  'raw',
  'required',
  'description',
  'default',
  'possible_values',
];
const OPTION_KEYS = ['flags', 'value_name', 'description', 'default', 'possible_values'];
const COMMAND_KEYS = [
  'path',
  'name',
  'about',
  'usage',
  'arguments',
  'options',
  'subcommands',
  'help',
];

const CLI_SOURCE = path.join(REPO_ROOT, 'crates/opendumper-cli/src/cli.rs');

function readStatusMap() {
  const document = JSON.parse(fs.readFileSync(CLI_STATUS_FILE, 'utf8'));
  if (document.schema_version !== 1) {
    throw new Error(`${CLI_STATUS_FILE}: unsupported schema_version`);
  }
  if (!document.statuses || typeof document.statuses !== 'object') {
    throw new Error(`${CLI_STATUS_FILE}: missing "statuses" object`);
  }
  for (const [commandPath, entry] of Object.entries(document.statuses)) {
    if (!ALLOWED_STATUSES.has(entry.status)) {
      throw new Error(
        `${CLI_STATUS_FILE}: ${commandPath} has invalid status ${JSON.stringify(entry.status)}`,
      );
    }
    if (!entry.evidence) {
      throw new Error(`${CLI_STATUS_FILE}: ${commandPath} has no evidence note`);
    }
  }
  const knownUnimplemented = document.known_unimplemented ?? [];
  if (!Array.isArray(knownUnimplemented)) {
    throw new Error(`${CLI_STATUS_FILE}: "known_unimplemented" must be an array`);
  }
  for (const variant of knownUnimplemented) {
    if (!(variant.command in document.statuses)) {
      throw new Error(
        `${CLI_STATUS_FILE}: known_unimplemented references unknown command ${JSON.stringify(variant.command)}`,
      );
    }
    if (typeof variant.option !== 'string' || !variant.option.startsWith('-')) {
      throw new Error(
        `${CLI_STATUS_FILE}: known_unimplemented for ${variant.command} has no option name`,
      );
    }
    if (variant.value !== null && typeof variant.value !== 'string') {
      throw new Error(
        `${CLI_STATUS_FILE}: known_unimplemented for ${variant.command} ${variant.option} has an invalid value`,
      );
    }
    if (!variant.evidence) {
      throw new Error(
        `${CLI_STATUS_FILE}: known_unimplemented for ${variant.command} ${variant.option} has no evidence note`,
      );
    }
  }
  return { statuses: document.statuses, knownUnimplemented };
}

function validateCliData(cli) {
  if (cli.commands.length === 0) {
    throw new Error('the CLI help capture produced no commands');
  }
  const seen = new Set();
  for (const command of cli.commands) {
    for (const key of COMMAND_KEYS) {
      if (!(key in command)) {
        throw new Error(`command ${command.path.join(' ')} is missing ${key}`);
      }
    }
    const key = command.path.join(' ');
    if (seen.has(key)) {
      throw new Error(`duplicate command path: ${key}`);
    }
    seen.add(key);
    if (!command.about) {
      throw new Error(`${key}: empty about/description`);
    }
    if (!command.usage) {
      throw new Error(`${key}: empty usage line`);
    }
    if (!/^Usage:/m.test(command.help)) {
      throw new Error(`${key}: raw help has no "Usage:" section`);
    }
    for (const argument of command.arguments) {
      for (const field of ARGUMENT_KEYS) {
        if (!(field in argument)) {
          throw new Error(`${key}: argument ${argument.raw} is missing ${field}`);
        }
      }
    }
    for (const option of command.options) {
      for (const field of OPTION_KEYS) {
        if (!(field in option)) {
          throw new Error(`${key}: option ${option.flags} is missing ${field}`);
        }
      }
    }
  }
}

function validateStatusCoverage(cli, statuses) {
  const commandPaths = new Set(cli.commands.map((command) => command.path.join(' ')));
  const missing = [...commandPaths].filter((commandPath) => !(commandPath in statuses));
  if (missing.length > 0) {
    throw new Error(
      `cli-status.json is missing implementation status for: ${missing.join(', ')}\n` +
        'Add an entry (implemented / partial / not_implemented) with an evidence note.',
    );
  }
  const stale = Object.keys(statuses).filter((commandPath) => !commandPaths.has(commandPath));
  if (stale.length > 0) {
    throw new Error(
      `cli-status.json has entries for commands that the CLI no longer exposes: ${stale.join(', ')}`,
    );
  }
}

function generatedContents({ cli, mcp, statuses, knownUnimplemented }) {
  return new Map([
    [GENERATED_FILES.cli, `${JSON.stringify(cli, null, 2)}\n`],
    [GENERATED_FILES.mcp, `${JSON.stringify(mcp, null, 2)}\n`],
    [
      GENERATED_FILES.cliPage,
      renderCliPage({ cli, statuses, knownUnimplemented, locale: 'en' }),
    ],
    [
      GENERATED_FILES.cliPageJa,
      renderCliPage({ cli, statuses, knownUnimplemented, locale: 'ja' }),
    ],
    [GENERATED_FILES.mcpPage, renderMcpPage({ mcp, locale: 'en' })],
    [
      GENERATED_FILES.mcpPageJa,
      renderMcpPage({ mcp, locale: 'ja' }),
    ],
  ]);
}

function main() {
  const check = process.argv.includes('--check');
  assertNoHiddenOrAliasedCommands(fs.readFileSync(CLI_SOURCE, 'utf8'));
  const { statuses, knownUnimplemented } = readStatusMap();
  const binary = buildCli(REPO_ROOT);
  const exitContract = readExitCodeContract(REPO_ROOT);

  const cli = collectCliData({ binary });
  cli.exit_codes = {
    constants_source: 'crates/opendumper-cli/src/commands.rs',
    meanings_source: 'docs/cli.md §4',
    codes: exitContract.codes,
  };
  validateCliData(cli);
  validateStatusCoverage(cli, statuses);

  const mcp = collectMcpData({ repoRoot: REPO_ROOT, binary, exitContract });

  const outputs = generatedContents({ cli, mcp, statuses, knownUnimplemented });
  if (check) {
    const changed = [];
    for (const [file, content] of outputs) {
      if (!fs.existsSync(file) || fs.readFileSync(file, 'utf8') !== content) {
        changed.push(path.relative(REPO_ROOT, file));
      }
    }
    if (changed.length > 0) {
      process.stderr.write(
        `verify:docs: generated files are out of date:\n${changed
          .map((file) => `  - ${file}`)
          .join('\n')}\nRun: pnpm generate\n`,
      );
      process.exitCode = 1;
      return;
    }
    process.stdout.write(
      `verify:docs: OK (${outputs.size} generated files match the implementation)\n`,
    );
    return;
  }

  for (const [file, content] of outputs) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
  }
  process.stdout.write(
    `generate: wrote ${outputs.size} files ` +
      `(${cli.commands.length} command entries, ${mcp.tools.length} proposed MCP tools)\n`,
  );
}

main();
