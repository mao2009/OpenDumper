// Help-parser regression tests.
//
// The fixtures are the real `--help` output of target/debug/opendumper
// (root, `dump`, `mcp serve`) captured with COLUMNS=200. The wrapped
// possible-values fixture is derived from the real `dump` help by breaking one
// value description across two lines, as a narrow terminal would.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import { assertNoHiddenOrAliasedCommands, parseHelp } from '../lib/cli.mjs';

const FIXTURES = path.join(path.dirname(fileURLToPath(import.meta.url)), 'fixtures');

function fixture(name) {
  return fs.readFileSync(path.join(FIXTURES, name), 'utf8');
}

test('root help is parsed into about, usage, commands and options', () => {
  const parsed = parseHelp(fixture('help-root.txt'));
  assert.equal(parsed.about, 'Optical disc dumping, verification and preservation');
  assert.equal(parsed.usage, 'opendumper [OPTIONS] <COMMAND>');
  assert.ok(parsed.commands.some((command) => command.name === 'dump'));
  assert.ok(parsed.commands.some((command) => command.name === 'help'));
  assert.equal(parsed.options.length, 3);
  assert.deepEqual(parsed.options.map((option) => option.flags), ['--json', '-h, --help', '-V, --version']);
});

test('dump help parses possible values with their descriptions', () => {
  const parsed = parseHelp(fixture('help-dump.txt'));
  const format = parsed.options.find((option) => option.flags === '--format');
  assert.ok(format, '--format option is missing');
  assert.equal(format.default, 'bin-toc');
  assert.deepEqual(format.possible_values.map((value) => value.name), ['bin-toc', 'bin-cue', 'chd']);
  assert.equal(
    format.possible_values.find((value) => value.name === 'chd').description,
    'MAME Compressed Hunks of Data',
  );
});

test('an inline trailing [default: X] is parsed and stripped from the description', () => {
  const parsed = parseHelp(fixture('help-identify.txt'));
  const source = parsed.options.find((option) => option.flags === '--source');
  assert.ok(source, '--source option is missing');
  assert.equal(source.default, '/dev/sr0');
  assert.equal(source.description, 'Drive device path or image file');
});

test('mcp serve help has no subcommands but keeps its options', () => {
  const parsed = parseHelp(fixture('help-mcp-serve.txt'));
  assert.equal(parsed.about, 'Serve MCP over stdio');
  assert.equal(parsed.usage, 'opendumper mcp serve [OPTIONS]');
  assert.deepEqual(parsed.commands, []);
  assert.equal(parsed.options.length, 3);
});

test('an Options section renamed to Flags fails instead of yielding no options', () => {
  const mutated = fixture('help-root.txt').replace('\nOptions:', '\nFlags:');
  assert.notEqual(mutated, fixture('help-root.txt'));
  assert.throws(() => parseHelp(mutated), /Options\/Flags section but no option was parsed/);
});

test('an empty Options section fails', () => {
  const mutated = fixture('help-root.txt').replace(/\nOptions:[\s\S]*$/, '\nOptions:\n');
  assert.throws(() => parseHelp(mutated), /Options\/Flags section but no option was parsed/);
});

test('a Commands section without parsable entries fails', () => {
  const help = ['Tool', '', 'Usage: tool [OPTIONS]', '', 'Commands:', '    too-deep  Not a command entry', ''].join(
    '\n',
  );
  assert.throws(() => parseHelp(help), /Commands section but no subcommand was parsed/);
});

test('help without a Usage section fails', () => {
  assert.throws(() => parseHelp('Tool\n\nOptions:\n  -h, --help  Print help\n'), /no "Usage:" section/);
});

test('wrapped Possible values lines continue the value description', () => {
  const parsed = parseHelp(fixture('help-dump-wrapped-possible-values.txt'));
  const format = parsed.options.find((option) => option.flags === '--format');
  assert.equal(
    format.possible_values.find((value) => value.name === 'chd').description,
    'MAME Compressed Hunks of Data',
  );
  assert.equal(format.description, 'Image format to write (bin-toc, bin-cue; chd is not implemented)');
});

test('hidden commands and aliases are rejected until the generator supports them', () => {
  assert.doesNotThrow(() =>
    assertNoHiddenOrAliasedCommands('#[arg(long, global = true)]\npub json: bool,'),
  );
  assert.throws(
    () => assertNoHiddenOrAliasedCommands('#[command(hide = true)]\nMcp(McpArgs),'),
    /hidden or aliased command/,
  );
  assert.throws(
    () => assertNoHiddenOrAliasedCommands('#[command(alias = "m")]\nMcp(McpArgs),'),
    /hidden or aliased command/,
  );
});
