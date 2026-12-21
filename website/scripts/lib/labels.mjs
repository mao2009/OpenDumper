// Static presentation labels for the generated reference pages.
//
// Only section labels are translated. Command names, option names and help
// text stay exactly as the CLI prints them (English).

export const STATUS_LABELS = {
  en: {
    implemented: 'implemented',
    partial: 'partial',
    not_implemented: 'not implemented',
  },
  ja: {
    implemented: '実装済み',
    partial: '一部実装',
    not_implemented: '未実装',
  },
};

export const CLI_LABELS = {
  en: {
    title: 'CLI Reference',
    description: 'Generated command-line reference for the OpenDumper CLI',
    generated:
      'Generated page. This page is generated from the CLI implementation and `website/src/data/` by `website/scripts/generate.mjs`. Do not edit it by hand. Regenerate with `pnpm generate`.',
    helpLanguageNote: null,
    command: 'Command',
    version: 'Version',
    implementationStatus: 'Implementation status',
    statusIntro:
      'Status is curated in `website/src/data/cli-status.json` from `docs/cli.md` and `README.md`. A stub is never marked as implemented.',
    commands: 'Commands',
    usage: 'Usage',
    arguments: 'Arguments',
    options: 'Options',
    subcommands: 'Subcommands',
    none: 'None',
    rawHelp: 'Raw help output',
    exitCodes: 'Exit codes',
    exitCodesIntro:
      'Exit code values come from the `EXIT_*` constants in `crates/opendumper-cli/src/commands.rs`; meanings come from `docs/cli.md` §4.',
    code: 'Code',
    constant: 'Constant',
    meaning: 'Meaning',
    default: 'Default',
    possibleValues: 'Possible values',
    status: 'Status',
    evidence: 'Evidence',
    argument: 'Argument',
    option: 'Option',
    descriptionColumn: 'Description',
    notImplemented: 'not implemented',
  },
  ja: {
    title: 'CLI リファレンス',
    description: 'OpenDumper CLI の生成リファレンス',
    generated:
      '生成ページ。このページは CLI の実装と `website/src/data/` から `website/scripts/generate.mjs` が生成しています。手動で編集しないでください。再生成は `pnpm generate` です。',
    helpLanguageNote:
      '以下に引用する CLI のヘルプ本文は英語のままで、原文をそのまま保持しています。',
    command: 'コマンド',
    version: 'バージョン',
    implementationStatus: '実装状況',
    statusIntro:
      '状態は `docs/cli.md` と `README.md` に基づき `website/src/data/cli-status.json` で管理しています。スタブを実装済みとして扱いません。',
    commands: 'コマンド一覧',
    usage: '使い方',
    arguments: '引数',
    options: 'オプション',
    subcommands: 'サブコマンド',
    none: 'なし',
    rawHelp: '生のヘルプ出力',
    exitCodes: '終了コード',
    exitCodesIntro:
      '終了コードの値は `crates/opendumper-cli/src/commands.rs` の `EXIT_*` 定数、意味は `docs/cli.md` §4 に由来します。',
    code: 'コード',
    constant: '定数',
    meaning: '意味',
    default: '既定値',
    possibleValues: '取り得る値',
    status: '状態',
    evidence: '根拠',
    argument: '引数',
    option: 'オプション',
    descriptionColumn: '説明',
    notImplemented: '未実装',
  },
};

export const MCP_LABELS = {
  en: {
    title: 'MCP Reference',
    description: 'Model Context Protocol interface reference',
    generated:
      'Generated page. This page is generated from `docs/mcp.md` and `website/src/data/mcp.json` by `website/scripts/generate.mjs`. Do not edit it by hand. Regenerate with `pnpm generate`.',
    warning:
      'Not implemented in v0.1.0. `opendumper mcp serve` returns `NOT_IMPLEMENTED` and exits with code {exitCode}. The tool names, schemas and error vocabulary on this page are design proposals from `docs/mcp.md`; they are not an available API.',
    implementationStatus: 'Implementation status',
    status: 'Status',
    mcpServe: '`opendumper mcp serve` in v0.1.0',
    exitCode: 'exit',
    docsStatus: 'Design document status',
    transport: 'Transport',
    transportNotes: 'Transport notes (proposed)',
    tools: 'Tools (proposed)',
    toolsIntro:
      'Every tool below is a proposal. No JSON schema is published, so `schema` is `null`; do not treat these names as an API.',
    tool: 'Tool',
    availability: 'Availability',
    schema: 'Schema',
    input: 'Input (docs/mcp.md)',
    output: 'Output (docs/mcp.md)',
    proposed: 'proposed',
    notPublished: 'not published',
    sourceNote:
      'Input and output summaries are quoted from `docs/mcp.md` (a Japanese design document). Tool and field names are unchanged.',
    security: 'Security constraints',
    errorVocabulary: 'Error vocabulary (design)',
    errorVocabularyIntro:
      'Design only. A future MCP server would reuse the CLI error-code vocabulary; the CLI exit code is shown for reference and is not an MCP protocol value.',
    code: 'Code',
    situation: 'Situation (docs/mcp.md §8)',
    cliExitCode: 'CLI exit code (derived)',
  },
  ja: {
    title: 'MCP リファレンス',
    description: 'Model Context Protocol インターフェースのリファレンス',
    generated:
      '生成ページ。このページは `docs/mcp.md` と `website/src/data/mcp.json` から `website/scripts/generate.mjs` が生成しています。手動で編集しないでください。再生成は `pnpm generate` です。',
    warning:
      'v0.1.0 では未実装です。`opendumper mcp serve` は `NOT_IMPLEMENTED` を返し、終了コード {exitCode} で終了します。このページのツール名・スキーマ・エラー語彙は `docs/mcp.md` の設計提案であり、利用可能な API ではありません。',
    implementationStatus: '実装状況',
    status: '状態',
    mcpServe: 'v0.1.0 の `opendumper mcp serve`',
    exitCode: '終了コード',
    docsStatus: '設計文書の状態',
    transport: 'トランスポート',
    transportNotes: 'トランスポートの備考 (提案)',
    tools: 'ツール (提案)',
    toolsIntro:
      '以下のツールはすべて提案です。JSON スキーマは公開されていないため `schema` は `null` です。これらの名前を API として扱わないでください。',
    tool: 'ツール',
    availability: '提供状況',
    schema: 'スキーマ',
    input: '入力 (docs/mcp.md)',
    output: '出力 (docs/mcp.md)',
    proposed: '提案',
    notPublished: '未公開',
    sourceNote:
      '入力・出力の要約は `docs/mcp.md` (日本語の設計文書) からの引用です。ツール名とフィールド名は原文のままです。',
    security: 'セキュリティ制約',
    errorVocabulary: 'エラー語彙 (設計)',
    errorVocabularyIntro:
      '設計のみです。将来の MCP サーバーは CLI のエラーコード語彙を再利用する想定です。CLI 終了コードは参考として示しており、MCP プロトコルの値ではありません。',
    code: 'コード',
    situation: '状況 (docs/mcp.md §8)',
    cliExitCode: 'CLI 終了コード (導出)',
  },
};

export const EXIT_MEANINGS_EN = {
  0: 'Success',
  1: 'Internal error',
  2: 'Argument or configuration error',
  3: 'Unsupported or not implemented',
  4: 'Device, permission or I/O error',
};

export function exitMeaning(locale, entry) {
  if (locale === 'ja') {
    return entry.meaning;
  }
  const meaning = EXIT_MEANINGS_EN[entry.code];
  if (!meaning) {
    throw new Error(`no English exit-code meaning for code ${entry.code}`);
  }
  return meaning;
}
