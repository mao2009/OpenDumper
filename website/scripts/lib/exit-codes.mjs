// Reads the exit-code contract from the Rust source and the CLI design doc.
//
// Values are never duplicated by hand: the `EXIT_*` constants and the
// `ErrorCode` -> `EXIT_*` mapping are parsed from
// `crates/opendumper-cli/src/commands.rs`, and the human meaning of each code
// is parsed from the table in `docs/cli.md` section 4.

import fs from 'node:fs';
import path from 'node:path';

const CONSTANT_PATTERN = /pub const (EXIT_[A-Z_]+): i32 = (\d+);/g;
const ARM_PATTERN =
  /((?:ErrorCode::[A-Za-z]+\s*(?:\|\s*)?)+)=>\s*(?:\{\s*)?(EXIT_[A-Z_]+)/g;
const TABLE_ROW_PATTERN = /^\|\s*(\d+)\s*\|\s*(.+?)\s*\|$/;

function sectionBody(text, heading) {
  const start = text.indexOf(heading);
  if (start < 0) {
    throw new Error(`section not found in docs/cli.md: ${heading}`);
  }
  const rest = text.slice(start + heading.length);
  const next = rest.search(/^## /m);
  return next < 0 ? rest : rest.slice(0, next);
}

export function readExitCodeContract(repoRoot) {
  const commandsSource = fs.readFileSync(
    path.join(repoRoot, 'crates/opendumper-cli/src/commands.rs'),
    'utf8',
  );
  const cliDoc = fs.readFileSync(path.join(repoRoot, 'docs/cli.md'), 'utf8');

  const constants = [];
  for (const match of commandsSource.matchAll(CONSTANT_PATTERN)) {
    constants.push({ name: match[1], value: Number(match[2]) });
  }
  if (constants.length === 0) {
    throw new Error('no EXIT_* constants found in crates/opendumper-cli/src/commands.rs');
  }
  const constantValues = new Map();
  for (const constant of constants) {
    if (constantValues.has(constant.name)) {
      throw new Error(`duplicate EXIT_* constant: ${constant.name}`);
    }
    constantValues.set(constant.name, constant.value);
  }
  const values = [...constantValues.values()];
  if (new Set(values).size !== values.length) {
    throw new Error('two EXIT_* constants share the same numeric value');
  }

  const errorCodeToConstant = new Map();
  for (const match of commandsSource.matchAll(ARM_PATTERN)) {
    const constant = match[2];
    if (!constantValues.has(constant)) {
      throw new Error(`exit_code() refers to unknown constant: ${constant}`);
    }
    for (const code of match[1].matchAll(/ErrorCode::([A-Za-z]+)/g)) {
      errorCodeToConstant.set(code[1], constant);
    }
  }
  if (errorCodeToConstant.size === 0) {
    throw new Error('no ErrorCode -> EXIT_* mapping found in commands.rs');
  }

  const table = sectionBody(cliDoc, '## 4. 終了コード');
  const meanings = new Map();
  for (const line of table.split('\n')) {
    const match = line.match(TABLE_ROW_PATTERN);
    if (match) {
      meanings.set(Number(match[1]), match[2]);
    }
  }

  const documented = new Set([0, ...values]);
  const actual = new Set(meanings.keys());
  const missing = [...documented].filter((code) => !actual.has(code));
  const extra = [...actual].filter((code) => !documented.has(code));
  if (missing.length > 0 || extra.length > 0) {
    throw new Error(
      `docs/cli.md exit-code table does not match commands.rs ` +
        `(missing: ${missing.join(', ') || 'none'}; extra: ${extra.join(', ') || 'none'})`,
    );
  }

  const codes = [...documented]
    .sort((left, right) => left - right)
    .map((code) => ({
      code,
      constant: constants.find((constant) => constant.value === code)?.name ?? null,
      meaning: meanings.get(code),
    }));

  return { codes, constantValues, errorCodeToConstant };
}

/** Convert an MCP-style code (`NOT_IMPLEMENTED`) to the Rust variant (`NotImplemented`). */
export function toRustVariant(code) {
  return code
    .split('_')
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1).toLowerCase())
    .join('');
}
