#!/usr/bin/env node
// Probes the built CLI against website/src/data/cli-status.json.
//
// Every command marked not_implemented, and every known-unimplemented option
// variant, must really return exit code 3 with error.code NOT_IMPLEMENTED.
// Implemented leaf commands must succeed. This catches a status map (or a CLI
// behaviour) that changed without being reviewed.

import fs from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

import { CLI_BINARY, CLI_STATUS_FILE, GENERATED_FILES } from './lib/paths.mjs';

const TIMEOUT_MS = 10_000;

// command path -> extra arguments. Never a real device or output path.
export const PROBES = {
  'opendumper identify': [],
  'opendumper plan': [],
  'opendumper status': ['JOB'],
  'opendumper cancel': ['JOB'],
  'opendumper resume': ['JOB'],
  'opendumper report': ['JOB'],
  'opendumper verify': ['IMAGE'],
  'opendumper compare': ['LEFT', 'RIGHT'],
  'opendumper mcp serve': [],
  'opendumper inspect': ['--drive', '/dev/null'],
  'opendumper dump': ['--format', 'zmd', '--output', 'unused-dir'],
};

// Partial commands can expose explicitly unsupported variants without being
// NOT_IMPLEMENTED as a whole. Keep these separate so status probes assert the
// precise structured error instead of conflating UNSUPPORTED with a stub.
export const UNSUPPORTED_PROBES = {
  'opendumper convert': ['IMAGE.cue', '--format', 'bin-toc', '--output', 'unused.toc'],
};

// Supported format choices can be checked safely through help without touching
// a device or requiring real media.
export const HELP_PROBES = {
  'opendumper dump': ['--format', 'chd'],
};

// Implemented leaves that must exit successfully without a NOT_IMPLEMENTED error.
export const IMPLEMENTED_LEAVES = ['opendumper doctor', 'opendumper drives'];

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function descendantsOf(commandPath, commandPaths) {
  return [...commandPaths].filter((candidate) => candidate.startsWith(`${commandPath} `));
}

/**
 * Every not_implemented command needs a probe. Parent commands are covered by
 * their leaves (a bare `opendumper mcp` is a usage error, not a stub).
 */
export function validateProbeCoverage({ commandPaths, statuses, knownUnimplemented, probes }) {
  const problems = [];
  for (const [commandPath, entry] of Object.entries(statuses)) {
    if (entry.status !== 'not_implemented') continue;
    const descendants = descendantsOf(commandPath, commandPaths);
    if (descendants.length > 0) {
      for (const descendant of descendants) {
        if (!(descendant in probes)) {
          problems.push(`no probe for ${descendant} (child of not_implemented ${commandPath})`);
        }
      }
    } else if (!(commandPath in probes)) {
      problems.push(`no probe for not_implemented ${commandPath}`);
    }
  }
  for (const variant of knownUnimplemented) {
    const args = probes[variant.command];
    if (!args) {
      problems.push(`no probe for known-unimplemented ${variant.command}`);
      continue;
    }
    if (!args.includes(variant.option)) {
      problems.push(`probe for ${variant.command} does not exercise ${variant.option} (known-unimplemented variant)`);
    }
    if (variant.value !== null && !args.includes(variant.value)) {
      problems.push(
        `probe for ${variant.command} does not exercise ${variant.option} ${variant.value} (known-unimplemented variant)`,
      );
    }
  }
  for (const commandPath of Object.keys(probes)) {
    if (!commandPaths.has(commandPath)) problems.push(`probe for unknown command ${commandPath}; the CLI changed`);
  }
  if (problems.length > 0) {
    throw new Error(
      `the CLI status map and the probe map disagree:\n${problems
        .map((problem) => `  - ${problem}`)
        .join('\n')}\nThe status map or the CLI changed and must be reviewed.`,
    );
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
    throw new Error(`${binary} ${args.join(' ')} ${reason}; the status map or the CLI changed and must be reviewed`);
  }
  return result;
}

function parseError(result, command) {
  try {
    return JSON.parse(result.stdout)?.error ?? null;
  } catch {
    throw new Error(`${command} did not return a JSON document (exit ${result.status}): ${result.stdout}`);
  }
}

function probeNotImplemented(binary, commandPath, args) {
  const command = commandPath.split(' ').slice(1);
  const result = run(binary, ['--json', ...command, ...args]);
  if (result.status !== 3) {
    throw new Error(
      `${commandPath} ${args.join(' ')} exited ${result.status}, expected 3; ` +
        'the status map or the CLI changed and must be reviewed',
    );
  }
  const error = parseError(result, commandPath);
  if (error?.code !== 'NOT_IMPLEMENTED') {
    throw new Error(
      `${commandPath} ${args.join(' ')} returned ${JSON.stringify(error?.code)}, ` +
        'expected NOT_IMPLEMENTED (UNSUPPORTED is not NOT_IMPLEMENTED); ' +
        'the status map or the CLI changed and must be reviewed',
    );
  }
  return { commandPath, args, exitCode: result.status, code: error.code };
}

function probeUnsupported(binary, commandPath, args) {
  const command = commandPath.split(' ').slice(1);
  const result = run(binary, ['--json', ...command, ...args]);
  if (result.status !== 3) {
    throw new Error(
      `${commandPath} ${args.join(' ')} exited ${result.status}, expected 3; ` +
        'the CLI status map or implementation changed and must be reviewed',
    );
  }
  const error = parseError(result, commandPath);
  if (error?.code !== 'UNSUPPORTED') {
    throw new Error(
      `${commandPath} ${args.join(' ')} returned ${JSON.stringify(error?.code)}, ` +
        'expected UNSUPPORTED',
    );
  }
  return { commandPath, args, exitCode: result.status, code: error.code };
}

function probeHelp(binary, commandPath, args) {
  const command = commandPath.split(' ').slice(1);
  const result = run(binary, [...command, ...args, '--help']);
  if (result.status !== 0 || !/^Usage:/m.test(result.stdout)) {
    throw new Error(`${commandPath} ${args.join(' ')} --help did not succeed: ${result.stderr || result.stdout}`);
  }
  return { commandPath, args, exitCode: result.status, code: null };
}

function probeImplemented(binary, commandPath) {
  const command = commandPath.split(' ').slice(1);
  const result = run(binary, ['--json', ...command]);
  if (result.status !== 0) {
    throw new Error(`${commandPath} exited ${result.status}, expected 0: ${result.stderr || result.stdout}`);
  }
  let document;
  try {
    document = JSON.parse(result.stdout);
  } catch {
    throw new Error(`${commandPath} did not return a JSON document: ${result.stdout}`);
  }
  if (document?.error?.code === 'NOT_IMPLEMENTED') {
    throw new Error(`${commandPath} is marked implemented but returned NOT_IMPLEMENTED`);
  }
  return { commandPath, args: [], exitCode: result.status, code: null };
}

function main() {
  if (!fs.existsSync(CLI_BINARY)) {
    process.stderr.write(
      `check:cli-status: ${CLI_BINARY} is missing; build it first (cargo build -p opendumper-cli)\n`,
    );
    process.exit(1);
  }
  const cli = readJson(GENERATED_FILES.cli);
  const statusDocument = readJson(CLI_STATUS_FILE);
  const commandPaths = new Set(cli.commands.map((command) => command.path.join(' ')));
  try {
    validateProbeCoverage({
      commandPaths,
      statuses: statusDocument.statuses,
      knownUnimplemented: statusDocument.known_unimplemented ?? [],
      probes: { ...PROBES, ...UNSUPPORTED_PROBES },
    });
  } catch (error) {
    process.stderr.write(`check:cli-status failed:\n${error.message}\n`);
    process.exit(1);
  }
  const results = [];
  try {
    for (const [commandPath, args] of Object.entries(PROBES)) {
      results.push(probeNotImplemented(CLI_BINARY, commandPath, args));
    }
    for (const [commandPath, args] of Object.entries(UNSUPPORTED_PROBES)) {
      results.push(probeUnsupported(CLI_BINARY, commandPath, args));
    }
    for (const [commandPath, args] of Object.entries(HELP_PROBES)) {
      results.push(probeHelp(CLI_BINARY, commandPath, args));
    }
    for (const commandPath of IMPLEMENTED_LEAVES) results.push(probeImplemented(CLI_BINARY, commandPath));
  } catch (error) {
    process.stderr.write(`check:cli-status failed:\n${error.message}\n`);
    process.exit(1);
  }
  process.stdout.write(
    `check:cli-status: OK (${results.length} probes)\n` +
      results
        .map(
          (result) =>
            `  - ${result.commandPath}${result.args.length ? ` ${result.args.join(' ')}` : ''}: ` +
            `exit ${result.exitCode}${result.code ? ` ${result.code}` : ''}`,
        )
        .join('\n') +
      '\n',
  );
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
