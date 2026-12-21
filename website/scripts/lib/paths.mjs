// Shared repository paths for the website generators.

import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(SCRIPT_DIR, '../../..');
export const WEBSITE_DIR = path.join(REPO_ROOT, 'website');
export const DATA_DIR = path.join(WEBSITE_DIR, 'src/data');
export const DOCS_DIR = path.join(WEBSITE_DIR, 'src/content/docs');
export const CLI_BINARY = path.join(REPO_ROOT, 'target/debug/opendumper');

export const GENERATED_FILES = {
  cli: path.join(DATA_DIR, 'cli.json'),
  mcp: path.join(DATA_DIR, 'mcp.json'),
  cliPage: path.join(DOCS_DIR, 'cli-reference.md'),
  cliPageJa: path.join(DOCS_DIR, 'ja/cli-reference.md'),
  mcpPage: path.join(DOCS_DIR, 'mcp-reference.md'),
  mcpPageJa: path.join(DOCS_DIR, 'ja/mcp-reference.md'),
};

export const CLI_STATUS_FILE = path.join(DATA_DIR, 'cli-status.json');
