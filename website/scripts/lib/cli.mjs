// Builds the real CLI and captures the help tree from the binary.

import { spawnSync } from 'node:child_process';
import path from 'node:path';

import { CLI_BINARY } from './paths.mjs';

const COLUMNS = '200';

function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    ...options,
  });
  if (result.error) throw new Error(`failed to run ${command}: ${result.error.message}`);
  return result;
}

export function buildCli(repoRoot) {
  process.stderr.write('building opendumper-cli ...\n');
  const result = run('cargo', ['build', '-p', 'opendumper-cli', '--locked'], {
    cwd: repoRoot,
  });
  if (result.status !== 0) {
    throw new Error(
      `cargo build -p opendumper-cli --locked failed (${result.status})\n` +
        `${result.stdout}\n${result.stderr}`,
    );
  }
  return CLI_BINARY;
}

function runCli(binary, args) {
  const result = run(binary, args, {
    env: { ...process.env, COLUMNS },
  });
  if (result.status !== 0) {
    throw new Error(`${path.basename(binary)} ${args.join(' ')} failed (${result.status})\n${result.stderr}`);
  }
  return result.stdout;
}

export function cliVersion(binary) {
  const output = runCli(binary, ['--version']).trim();
  const match = output.match(/^opendumper (\S+)$/);
  if (!match) throw new Error(`unexpected --version output: ${JSON.stringify(output)}`);
  return match[1];
}

function splitHead(head) {
  const match = head.match(/^(\S.*?) {2,}(\S.*)$/);
  if (match) return { name: match[1].trim(), inline: match[2].trim() };
  return { name: head.trim(), inline: '' };
}

function parseEntries(lines, isEntry) {
  const entries = [];
  let current = null;
  for (const raw of lines) {
    const line = raw.replace(/\s+$/, '');
    if (line === '') {
      if (current) current.lines.push('');
      continue;
    }
    if (isEntry(line)) {
      if (current) entries.push(current);
      current = { head: line.trim(), lines: [] };
      continue;
    }
    if (current) current.lines.push(line.trim());
  }
  if (current) entries.push(current);
  return entries;
}

function parseDescription(rawLines) {
  const descriptionLines = [];
  const possibleValues = [];
  let defaultValue = null;
  let inPossibleValues = false;
  for (const line of rawLines) {
    const trimmed = line.trim();
    if (trimmed === '') {
      // A blank line ends a Possible values block; anything after it belongs
      // to the description or to the next section.
      inPossibleValues = false;
      continue;
    }
    const defaultMatch = trimmed.match(/^\[default: (.*)\]$/);
    if (defaultMatch) {
      defaultValue = defaultMatch[1];
      inPossibleValues = false;
      continue;
    }
    // clap appends the default inline when the help fits on one line:
    // "Drive device path or image file [default: /dev/sr0]".
    const possibleMatch = trimmed.match(/^\[possible values: (.*)\]$/);
    if (possibleMatch) {
      for (const value of possibleMatch[1].split(',')) possibleValues.push({ name: value.trim(), description: '' });
      inPossibleValues = false;
      continue;
    }
    if (trimmed === 'Possible values:') {
      inPossibleValues = true;
      continue;
    }
    if (inPossibleValues) {
      const valueMatch = trimmed.match(/^- ([^:]+):\s*(.*)$/);
      if (valueMatch) {
        possibleValues.push({
          name: valueMatch[1].trim(),
          description: valueMatch[2].trim(),
        });
        continue;
      }
      // Wrapped continuation of the previous possible value's description.
      if (possibleValues.length > 0) {
        const last = possibleValues[possibleValues.length - 1];
        last.description = last.description
          ? `${last.description} ${trimmed}`
          : trimmed;
        continue;
      }
      inPossibleValues = false;
    }
    const inlineDefault = trimmed.match(/^(.*\S)\s+\[default: (.+)\]$/);
    if (inlineDefault) {
      defaultValue = inlineDefault[2];
      descriptionLines.push(inlineDefault[1]);
      continue;
    }
    descriptionLines.push(trimmed);
  }
  return {
    description: descriptionLines.join(' '),
    default: defaultValue,
    possibleValues,
  };
}

function splitFlags(name) {
  const match = name.match(/^(.*?)\s*<([^>]+)>$/);
  if (match) return { flags: match[1].trim(), valueName: match[2] };
  return { flags: name, valueName: null };
}

const looksLikeCommand = (line) => /^ {2}\S/.test(line) && !/^ {4}/.test(line);
const looksLikeOption = (line) => /^ {2,6}-{1,2}\S/.test(line);
const looksLikeArgument = (line) => /^ {2,6}<[^>]+>/.test(line);

function sectionHeader(help, name) {
  return new RegExp(`^${name}:`, 'm').test(help);
}

/**
 * Fail loudly when the raw help text and the parsed structure disagree.
 *
 * A silent regression here would publish an empty reference page, so every
 * section that the raw help announces must have produced parsed entries.
 */
function assertHelpStructure({ help, about, usage, commands, declaredCommands, argumentsList, options }) {
  if (!sectionHeader(help, 'Usage')) throw new Error('help output has no "Usage:" section');
  if (!usage) throw new Error('help output has an empty usage line');
  if (!about) throw new Error('help output has an empty about/description');
  if ((sectionHeader(help, 'Options') || sectionHeader(help, 'Flags')) && options.length === 0) {
    throw new Error('help output announces an Options/Flags section but no option was parsed');
  }
  if (sectionHeader(help, 'Commands') && commands.length === 0) {
    throw new Error('help output announces a Commands section but no subcommand was parsed');
  }
  if (sectionHeader(help, 'Arguments') && argumentsList.length === 0) {
    throw new Error('help output announces an Arguments section but no argument was parsed');
  }
  const parsedNames = new Set(commands.map((command) => command.name));
  const missing = declaredCommands.filter((name) => !parsedNames.has(name));
  if (missing.length > 0) throw new Error(`help output lists unparsed subcommands: ${missing.join(', ')}`);
}

/**
 * Hidden commands and aliases do not appear in `--help`, so the generated
 * reference would silently omit them. Require the generator to be extended
 * before such an attribute is added to the CLI.
 */
export function assertNoHiddenOrAliasedCommands(source) {
  const attributes = source.match(/#\[[^\]]*\]/g) ?? [];
  const offending = attributes.filter((attribute) => /\b(?:hide|alias)\b/.test(attribute));
  if (offending.length > 0) {
    throw new Error(
      'crates/opendumper-cli/src/cli.rs declares a hidden or aliased command:\n' +
        `${offending.map((attribute) => `  ${attribute}`).join('\n')}\n` +
        'The website help generator must be extended to capture hidden commands and aliases first.',
    );
  }
}

/** Parse one `--help` output into its sections. */
export function parseHelp(help) {
  const lines = help.replace(/\r\n/g, '\n').split('\n');
  const sections = { about: [], usage: [], commands: [], arguments: [], options: [] };
  let current = null;
  for (const line of lines) {
    const header = line.match(/^(Usage|Commands|Arguments|Options):(.*)$/);
    if (header) {
      current = header[1].toLowerCase();
      if (header[2].trim() !== '') sections[current].push(header[2].trim());
      continue;
    }
    if (current) {
      sections[current].push(line);
    } else {
      sections.about.push(line);
    }
  }
  const about = sections.about
    .map((line) => line.trim())
    .filter(Boolean)
    .join(' ');
  const commands = parseEntries(sections.commands, looksLikeCommand).map((entry) => {
    const { name, inline } = splitHead(entry.head);
    const extra = entry.lines.filter(Boolean).join(' ');
    return { name, about: [inline, extra].filter(Boolean).join(' ') };
  });
  const argumentsList = parseEntries(sections.arguments, looksLikeArgument).map((entry) => {
    const { name, inline } = splitHead(entry.head);
    const parsed = parseDescription([inline, ...entry.lines]);
    const raw = name;
    const required = raw.startsWith('<');
    const bare = raw.replace(/^[<[]|[>\]]$/g, '');
    return {
      name: bare,
      raw,
      required,
      description: parsed.description,
      default: parsed.default,
      possible_values: parsed.possibleValues,
    };
  });
  const options = parseEntries(sections.options, looksLikeOption).map((entry) => {
    const { name, inline } = splitHead(entry.head);
    const parsed = parseDescription([inline, ...entry.lines]);
    const { flags, valueName } = splitFlags(name);
    return {
      flags,
      value_name: valueName,
      description: parsed.description,
      default: parsed.default,
      possible_values: parsed.possibleValues,
    };
  });
  const declaredCommands = sections.commands
    .filter((line) => looksLikeCommand(line))
    .map((line) => splitHead(line.trim()).name);
  assertHelpStructure({
    help,
    about,
    usage: sections.usage.map((line) => line.trim()).filter(Boolean).join(' '),
    commands,
    declaredCommands,
    argumentsList,
    options,
  });
  return {
    about,
    usage: sections.usage.map((line) => line.trim()).filter(Boolean).join(' '),
    arguments: argumentsList,
    options,
    commands,
  };
}

/**
 * Capture the root command and every subcommand recursively.
 *
 * clap's built-in `help` command is skipped: it is generated by the parser and
 * has no implementation of its own.
 */
export function collectCliData({ binary }) {
  const version = cliVersion(binary);
  const commands = [];
  const visit = (commandPath) => {
    const help = runCli(binary, [...commandPath.slice(1), '--help']);
    const parsed = parseHelp(help);
    const subcommands = parsed.commands.filter((command) => command.name !== 'help');
    commands.push({
      path: commandPath,
      name: commandPath[commandPath.length - 1],
      about: parsed.about,
      usage: parsed.usage,
      arguments: parsed.arguments,
      options: parsed.options,
      subcommands,
      help,
    });
    for (const subcommand of subcommands) visit([...commandPath, subcommand.name]);
  };
  visit(['opendumper']);
  return {
    schema_version: 1,
    generator: {
      script: 'website/scripts/generate.mjs',
      build_command: 'cargo build -p opendumper-cli --locked',
      binary: 'target/debug/opendumper',
      help_command: 'target/debug/opendumper <command path> --help',
      columns: Number(COLUMNS),
    },
    cli: { name: 'opendumper', version },
    commands,
  };
}
