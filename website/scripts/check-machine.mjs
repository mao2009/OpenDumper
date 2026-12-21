#!/usr/bin/env node
// Machine checks for the generated data files: valid JSON, required keys and
// no local paths, usernames, timestamps or credentials.

import fs from 'node:fs';
import os from 'node:os';

import { CLI_STATUS_FILE, GENERATED_FILES } from './lib/paths.mjs';

const failures = [];

function fail(message) {
  failures.push(message);
}

function readJson(file, label) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch (error) {
    fail(`${label}: invalid JSON (${error.message})`);
    return null;
  }
}

function requireKeys(object, label, keys) {
  for (const key of keys) {
    if (!(key in object)) {
      fail(`${label}: missing required key "${key}"`);
    }
  }
}

const cli = readJson(GENERATED_FILES.cli, 'cli.json');
if (cli) {
  requireKeys(cli, 'cli.json', ['schema_version', 'generator', 'cli', 'commands', 'exit_codes']);
  if (cli.schema_version !== 1) {
    fail(`cli.json: schema_version is ${cli.schema_version}, expected 1`);
  }
  if (!Array.isArray(cli.commands) || cli.commands.length === 0) {
    fail('cli.json: "commands" must be a non-empty array');
  } else {
    const commandPaths = new Set();
    for (const command of cli.commands) {
      const label = `cli.json: command ${Array.isArray(command.path) ? command.path.join(' ') : '?'}`;
      requireKeys(command, label, [
        'path',
        'name',
        'about',
        'usage',
        'arguments',
        'options',
        'subcommands',
        'help',
      ]);
      if (!Array.isArray(command.path) || command.path.length === 0) {
        fail(`${label}: "path" must be a non-empty array`);
      } else {
        const key = command.path.join(' ');
        if (commandPaths.has(key)) {
          fail(`${label}: duplicate command path`);
        }
        commandPaths.add(key);
      }
      for (const field of ['arguments', 'options', 'subcommands']) {
        if (!Array.isArray(command[field])) {
          fail(`${label}: "${field}" must be an array`);
        }
      }
      if (typeof command.help !== 'string' || command.help.trim() === '') {
        fail(`${label}: "help" must be non-empty raw help text`);
      }
    }
    cli.commandPaths = commandPaths;
  }
  if (!cli.exit_codes || !Array.isArray(cli.exit_codes.codes) || cli.exit_codes.codes.length === 0) {
    fail('cli.json: "exit_codes.codes" must be a non-empty array');
  } else {
    for (const entry of cli.exit_codes.codes) {
      if (typeof entry.code !== 'number') {
        fail('cli.json: exit code entry has a non-numeric code');
      }
      if (typeof entry.meaning !== 'string' || entry.meaning.trim() === '') {
        fail(`cli.json: exit code ${entry.code} has no meaning`);
      }
      if (entry.constant !== null && typeof entry.constant !== 'string') {
        fail(`cli.json: exit code ${entry.code} has an invalid constant`);
      }
    }
  }
}

const mcp = readJson(GENERATED_FILES.mcp, 'mcp.json');
if (mcp) {
  requireKeys(mcp, 'mcp.json', [
    'schema_version',
    'implementation_status',
    'transport',
    'tools',
    'security_constraints',
    'error_vocabulary',
  ]);
  if (mcp.schema_version !== 1) {
    fail(`mcp.json: schema_version is ${mcp.schema_version}, expected 1`);
  }
  if (mcp.implementation_status !== 'not_implemented') {
    fail('mcp.json: implementation_status must be "not_implemented"');
  }
  if (mcp.transport !== 'stdio (proposed)') {
    fail('mcp.json: transport must be "stdio (proposed)"');
  }
  if (!mcp.mcp_serve || typeof mcp.mcp_serve.exit_code !== 'number' || !mcp.mcp_serve.error) {
    fail('mcp.json: mcp_serve must record the command exit code and error');
  }
  if (!Array.isArray(mcp.tools) || mcp.tools.length === 0) {
    fail('mcp.json: "tools" must be a non-empty array');
  } else {
    const names = new Set();
    for (const tool of mcp.tools) {
      if (!tool.name || names.has(tool.name)) {
        fail(`mcp.json: tool name missing or duplicated: ${tool.name}`);
      }
      names.add(tool.name);
      if (tool.availability !== 'proposed') {
        fail(`mcp.json: tool ${tool.name} must have availability "proposed"`);
      }
      if (tool.schema !== null) {
        fail(`mcp.json: tool ${tool.name} must not invent a schema`);
      }
    }
  }
  if (!Array.isArray(mcp.security_constraints) || mcp.security_constraints.length === 0) {
    fail('mcp.json: "security_constraints" must be a non-empty array');
  }
  if (
    !mcp.error_vocabulary ||
    mcp.error_vocabulary.status !== 'design' ||
    !Array.isArray(mcp.error_vocabulary.codes) ||
    mcp.error_vocabulary.codes.length === 0
  ) {
    fail('mcp.json: "error_vocabulary" must be a non-empty design vocabulary');
  }
}

const statuses = readJson(CLI_STATUS_FILE, 'cli-status.json');
if (statuses) {
  requireKeys(statuses, 'cli-status.json', ['schema_version', 'statuses']);
  if (statuses.schema_version !== 1) {
    fail(`cli-status.json: schema_version is ${statuses.schema_version}, expected 1`);
  }
  const allowed = new Set(['implemented', 'partial', 'not_implemented']);
  const entries = Object.entries(statuses.statuses ?? {});
  if (entries.length === 0) {
    fail('cli-status.json: "statuses" must not be empty');
  }
  for (const [commandPath, entry] of entries) {
    if (!allowed.has(entry.status)) {
      fail(`cli-status.json: ${commandPath} has invalid status ${JSON.stringify(entry.status)}`);
    }
    if (typeof entry.evidence !== 'string' || entry.evidence.trim() === '') {
      fail(`cli-status.json: ${commandPath} has no evidence note`);
    }
  }
  if (cli?.commandPaths) {
    const missing = [...cli.commandPaths].filter((commandPath) => !(commandPath in statuses.statuses));
    const stale = entries
      .map(([commandPath]) => commandPath)
      .filter((commandPath) => !cli.commandPaths.has(commandPath));
    if (missing.length > 0) {
      fail(`cli-status.json: missing status for ${missing.join(', ')}`);
    }
    if (stale.length > 0) {
      fail(`cli-status.json: stale status for ${stale.join(', ')}`);
    }
  }
}

const files = [GENERATED_FILES.cli, GENERATED_FILES.mcp, CLI_STATUS_FILE];
const text = files.map((file) => fs.readFileSync(file, 'utf8')).join('\n');
const forbidden = [
  { label: 'home directory path', pattern: /\/home\// },
  { label: 'macOS user path', pattern: /\/Users\// },
  { label: 'root home path', pattern: /\/root\// },
  { label: 'temporary path', pattern: /\/tmp\// },
  { label: 'Windows absolute path', pattern: /[A-Za-z]:\\\\/ },
  { label: 'file URL', pattern: /file:\/\// },
  { label: 'timestamp', pattern: /\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/ },
  {
    label: 'credential-like key',
    pattern: /\b(?:api[_-]?key|secret|password|passwd|access[_-]?token|authorization)\b/i,
  },
];
const { username } = os.userInfo();
if (username && username !== 'root' && username.length >= 3) {
  const escaped = username.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  forbidden.push({
    label: 'local username',
    pattern: new RegExp(`(^|[^A-Za-z0-9_-])${escaped}([^A-Za-z0-9_-]|$)`),
  });
}
for (const { label, pattern } of forbidden) {
  const match = text.match(pattern);
  if (match) {
    fail(`generated data contains a ${label}: ${JSON.stringify(match[0])}`);
  }
}

if (failures.length > 0) {
  process.stderr.write(
    `check:machine failed:\n${failures.map((failure) => `  - ${failure}`).join('\n')}\n`,
  );
  process.exit(1);
}

process.stdout.write(
  `check:machine: OK (3 files, ${cli.commands.length} command entries, ${mcp.tools.length} proposed MCP tools)\n`,
);
