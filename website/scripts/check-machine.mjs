#!/usr/bin/env node
// Machine checks for the generated data files: valid JSON, required keys and
// no local paths, usernames, timestamps or credentials.
//
// The forbidden-content patterns and the fatal UTF-8 decoder are exported so
// check-ai.mjs validates the AI artifacts against the same rules.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { CLI_STATUS_FILE, GENERATED_FILES } from './lib/paths.mjs';

// Decodes UTF-8 strictly: invalid bytes throw instead of becoming U+FFFD.
export function decodeUtf8Fatal(buffer) {
  return new TextDecoder('utf-8', { fatal: true }).decode(buffer);
}

// Content that must never be published: absolute local paths, home
// directories, the local username and credential-like values.
export function forbiddenPatterns(username) {
  const patterns = [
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
  if (username && username !== 'root' && username.length >= 3) {
    const escaped = username.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    patterns.push({
      label: 'local username',
      pattern: new RegExp(`(^|[^A-Za-z0-9_-])${escaped}([^A-Za-z0-9_-]|$)`),
    });
  }
  return patterns;
}

export function findForbidden(text, patterns) {
  const found = [];
  for (const { label, pattern } of patterns) {
    const match = text.match(pattern);
    if (match) {
      found.push({ label, match: match[0] });
    }
  }
  return found;
}

function readJson(file, label, failures) {
  try {
    const text = decodeUtf8Fatal(fs.readFileSync(file));
    return JSON.parse(text);
  } catch (error) {
    failures.push(`${label}: invalid JSON (${error.message})`);
    return null;
  }
}

function requireKeys(object, label, keys, failures) {
  for (const key of keys) {
    if (!(key in object)) {
      failures.push(`${label}: missing required key "${key}"`);
    }
  }
}

export function main() {
  const failures = [];

  const cli = readJson(GENERATED_FILES.cli, 'cli.json', failures);
  if (cli) {
    requireKeys(cli, 'cli.json', ['schema_version', 'generator', 'cli', 'commands', 'exit_codes'], failures);
    if (cli.schema_version !== 1) {
      failures.push(`cli.json: schema_version is ${cli.schema_version}, expected 1`);
    }
    if (!Array.isArray(cli.commands) || cli.commands.length === 0) {
      failures.push('cli.json: "commands" must be a non-empty array');
    } else {
      const commandPaths = new Set();
      for (const command of cli.commands) {
        const label = `cli.json: command ${Array.isArray(command.path) ? command.path.join(' ') : '?'}`;
        requireKeys(
          command,
          label,
          ['path', 'name', 'about', 'usage', 'arguments', 'options', 'subcommands', 'help'],
          failures,
        );
        if (!Array.isArray(command.path) || command.path.length === 0) {
          failures.push(`${label}: "path" must be a non-empty array`);
        } else {
          const key = command.path.join(' ');
          if (commandPaths.has(key)) {
            failures.push(`${label}: duplicate command path`);
          }
          commandPaths.add(key);
        }
        for (const field of ['arguments', 'options', 'subcommands']) {
          if (!Array.isArray(command[field])) {
            failures.push(`${label}: "${field}" must be an array`);
          }
        }
        if (typeof command.help !== 'string' || command.help.trim() === '') {
          failures.push(`${label}: "help" must be non-empty raw help text`);
        }
      }
      cli.commandPaths = commandPaths;
    }
    if (!cli.exit_codes || !Array.isArray(cli.exit_codes.codes) || cli.exit_codes.codes.length === 0) {
      failures.push('cli.json: "exit_codes.codes" must be a non-empty array');
    } else {
      for (const entry of cli.exit_codes.codes) {
        if (typeof entry.code !== 'number') {
          failures.push('cli.json: exit code entry has a non-numeric code');
        }
        if (typeof entry.meaning !== 'string' || entry.meaning.trim() === '') {
          failures.push(`cli.json: exit code ${entry.code} has no meaning`);
        }
        if (entry.constant !== null && typeof entry.constant !== 'string') {
          failures.push(`cli.json: exit code ${entry.code} has an invalid constant`);
        }
      }
    }
  }

  const mcp = readJson(GENERATED_FILES.mcp, 'mcp.json', failures);
  if (mcp) {
    requireKeys(
      mcp,
      'mcp.json',
      [
        'schema_version',
        'implementation_status',
        'transport',
        'tools',
        'security_constraints',
        'error_vocabulary',
      ],
      failures,
    );
    if (mcp.schema_version !== 1) {
      failures.push(`mcp.json: schema_version is ${mcp.schema_version}, expected 1`);
    }
    if (mcp.implementation_status !== 'not_implemented') {
      failures.push('mcp.json: implementation_status must be "not_implemented"');
    }
    if (mcp.transport !== 'stdio (proposed)') {
      failures.push('mcp.json: transport must be "stdio (proposed)"');
    }
    if (!mcp.mcp_serve || typeof mcp.mcp_serve.exit_code !== 'number' || !mcp.mcp_serve.error) {
      failures.push('mcp.json: mcp_serve must record the command exit code and error');
    }
    if (!Array.isArray(mcp.tools) || mcp.tools.length === 0) {
      failures.push('mcp.json: "tools" must be a non-empty array');
    } else {
      const names = new Set();
      for (const tool of mcp.tools) {
        if (!tool.name || names.has(tool.name)) {
          failures.push(`mcp.json: tool name missing or duplicated: ${tool.name}`);
        }
        names.add(tool.name);
        if (tool.availability !== 'proposed') {
          failures.push(`mcp.json: tool ${tool.name} must have availability "proposed"`);
        }
        if (tool.schema !== null) {
          failures.push(`mcp.json: tool ${tool.name} must not invent a schema`);
        }
      }
    }
    if (!Array.isArray(mcp.security_constraints) || mcp.security_constraints.length === 0) {
      failures.push('mcp.json: "security_constraints" must be a non-empty array');
    }
    if (
      !mcp.error_vocabulary ||
      mcp.error_vocabulary.status !== 'design' ||
      !Array.isArray(mcp.error_vocabulary.codes) ||
      mcp.error_vocabulary.codes.length === 0
    ) {
      failures.push('mcp.json: "error_vocabulary" must be a non-empty design vocabulary');
    }
  }

  const statuses = readJson(CLI_STATUS_FILE, 'cli-status.json', failures);
  if (statuses) {
    requireKeys(statuses, 'cli-status.json', ['schema_version', 'statuses'], failures);
    if (statuses.schema_version !== 1) {
      failures.push(`cli-status.json: schema_version is ${statuses.schema_version}, expected 1`);
    }
    const allowed = new Set(['implemented', 'partial', 'not_implemented']);
    const entries = Object.entries(statuses.statuses ?? {});
    if (entries.length === 0) {
      failures.push('cli-status.json: "statuses" must not be empty');
    }
    for (const [commandPath, entry] of entries) {
      if (!allowed.has(entry.status)) {
        failures.push(`cli-status.json: ${commandPath} has invalid status ${JSON.stringify(entry.status)}`);
      }
      if (typeof entry.evidence !== 'string' || entry.evidence.trim() === '') {
        failures.push(`cli-status.json: ${commandPath} has no evidence note`);
      }
    }
    if (cli?.commandPaths) {
      const missing = [...cli.commandPaths].filter((commandPath) => !(commandPath in statuses.statuses));
      const stale = entries
        .map(([commandPath]) => commandPath)
        .filter((commandPath) => !cli.commandPaths.has(commandPath));
      if (missing.length > 0) {
        failures.push(`cli-status.json: missing status for ${missing.join(', ')}`);
      }
      if (stale.length > 0) {
        failures.push(`cli-status.json: stale status for ${stale.join(', ')}`);
      }
    }
  }

  const files = [GENERATED_FILES.cli, GENERATED_FILES.mcp, CLI_STATUS_FILE];
  const text = files.map((file) => decodeUtf8Fatal(fs.readFileSync(file))).join('\n');
  const patterns = forbiddenPatterns(os.userInfo().username);
  for (const { label, match } of findForbidden(text, patterns)) {
    failures.push(`generated data contains a ${label}: ${JSON.stringify(match)}`);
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
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
