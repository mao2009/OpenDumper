// Extracts the proposed MCP surface from docs/mcp.md.
//
// There is no MCP server in v0.1.0. Everything here is marked as a design
// proposal, and no JSON schema is invented.

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

import { toRustVariant } from './exit-codes.mjs';

function sectionBody(text, heading) {
  const start = text.indexOf(heading);
  if (start < 0) {
    throw new Error(`section not found in docs/mcp.md: ${heading}`);
  }
  const rest = text.slice(start + heading.length);
  const next = rest.search(/^## /m);
  return next < 0 ? rest : rest.slice(0, next);
}

function plain(text) {
  return text.replace(/\*\*/g, '').replace(/\s+/g, ' ').trim();
}

function parseTools(doc) {
  const body = sectionBody(doc, '## 3. ツール (提案)');
  const tools = [];
  for (const line of body.split('\n')) {
    const match = line.match(/^\|\s*`([^`]+)`\s*\|\s*(.*?)\s*\|\s*(.*?)\s*\|$/);
    if (!match) {
      continue;
    }
    tools.push({
      name: match[1],
      availability: 'proposed',
      schema: null,
      input: match[2].trim(),
      output: match[3].trim(),
    });
  }
  if (tools.length === 0) {
    throw new Error('no MCP tools found in docs/mcp.md section 3');
  }
  return tools;
}

function parseNumberedList(body) {
  const items = [];
  let current = null;
  for (const raw of body.split('\n')) {
    const line = raw.trim();
    const match = line.match(/^(\d+)\.\s+(.*)$/);
    if (match) {
      if (current) {
        items.push(current);
      }
      current = { id: Number(match[1]), text: plain(match[2]) };
      continue;
    }
    if (current && line !== '') {
      current.text = plain(`${current.text} ${line}`);
    }
  }
  if (current) {
    items.push(current);
  }
  return items;
}

function parseBullets(body) {
  const items = [];
  let current = null;
  for (const raw of body.split('\n')) {
    const line = raw.trim();
    if (line.startsWith('- ')) {
      if (current) {
        items.push(current);
      }
      current = plain(line.slice(2));
      continue;
    }
    if (current && line !== '') {
      current = plain(`${current} ${line}`);
    }
  }
  if (current) {
    items.push(current);
  }
  return items;
}

function parseErrorTable(doc, exitContract) {
  const body = sectionBody(doc, '## 8. エラー');
  const codes = [];
  for (const line of body.split('\n')) {
    const match = line.match(/^\|\s*(.*?)\s*\|\s*`([A-Z_]+)`\s*\|$/);
    if (!match) {
      continue;
    }
    const situation = match[1];
    const code = match[2];
    const constant = exitContract.errorCodeToConstant.get(toRustVariant(code)) ?? null;
    codes.push({
      code,
      situation,
      cli_exit_constant: constant,
      cli_exit_code: constant === null ? null : exitContract.constantValues.get(constant),
    });
  }
  if (codes.length === 0) {
    throw new Error('no error codes found in docs/mcp.md section 8');
  }
  return codes;
}

function measureMcpServe(binary) {
  const result = spawnSync(binary, ['--json', 'mcp', 'serve'], {
    encoding: 'utf8',
    timeout: 15_000,
    maxBuffer: 1024 * 1024,
  });
  if (result.error) {
    throw new Error(`could not run opendumper mcp serve: ${result.error.message}`);
  }
  if (result.status === 0) {
    throw new Error(
      'opendumper mcp serve succeeded; the MCP reference generator must be updated',
    );
  }
  let document;
  try {
    document = JSON.parse(result.stdout);
  } catch {
    throw new Error(`opendumper mcp serve did not return a JSON document: ${result.stdout}`);
  }
  if (!document.error) {
    throw new Error(`unexpected opendumper mcp serve output: ${result.stdout}`);
  }
  return {
    command: 'opendumper mcp serve',
    exit_code: result.status,
    error: {
      code: document.error.code,
      message: document.error.message,
    },
  };
}

export function parseStatusNote(doc) {
  return doc.match(/^- 状態:\s*(.+)$/m)?.[1]?.trim() ?? null;
}

export function collectMcpData({ repoRoot, binary, exitContract }) {
  const doc = fs.readFileSync(path.join(repoRoot, 'docs/mcp.md'), 'utf8');
  const statusNote = parseStatusNote(doc);

  return {
    schema_version: 1,
    generator: {
      script: 'website/scripts/generate.mjs',
      source: 'docs/mcp.md',
      binary: 'target/debug/opendumper',
    },
    implementation_status: 'not_implemented',
    status_note: statusNote,
    mcp_serve: measureMcpServe(binary),
    transport: 'stdio (proposed)',
    transport_notes: parseBullets(sectionBody(doc, '## 2. Transport')),
    tools: parseTools(doc),
    security_constraints: parseNumberedList(
      sectionBody(doc, '## 6. セキュリティ制約'),
    ),
    error_vocabulary: {
      status: 'design',
      note: 'Design proposal only; not an available API. CLI exit codes are derived from crates/opendumper-cli/src/commands.rs.',
      codes: parseErrorTable(doc, exitContract),
    },
  };
}
