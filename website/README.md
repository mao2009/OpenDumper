# OpenDumper website

The official website for OpenDumper, built with [Astro](https://astro.build/)
and [Starlight](https://starlight.astro.build/). It is a static site intended
for GitHub Pages at <https://mao2009.github.io/OpenDumper/>.

## Requirements

- Node.js `>=22.23.4` (Astro's current engine requirement; `package.json`
  records this floor)
- pnpm `12.30.1` (pinned in `packageManager`)

With Corepack available:

```sh
corepack enable
pnpm install
```

## Commands

```sh
pnpm install    # install dependencies
pnpm dev        # development server at http://localhost:4321/OpenDumper/
pnpm check      # TypeScript and Astro diagnostics (astro check)
pnpm build      # static build into dist/
pnpm preview    # serve the built site locally
```

`pnpm build` writes the site to `dist/`. Because `astro.config.mjs` sets
`base: '/OpenDumper'`, local URLs and generated asset URLs include that prefix.

## Structure

```text
website/
  astro.config.mjs          Site URL, base path, Starlight options and sidebar
  tsconfig.json            Strict TypeScript configuration for Astro
  src/
    content.config.ts      Starlight docs collection (docsLoader/docsSchema)
    content/docs/          English pages (default locale, served at the root)
    content/docs/ja/       Japanese pages
    styles/custom.css      Design baseline (light/dark, focus, disc motif)
```

The sidebar has twelve entries: Home, Download, Getting Started, CLI Reference,
MCP Reference, Supported Formats, Compatibility, Architecture, Roadmap,
Changelog, Contributing and License. Every page currently exists in English and
Japanese as a placeholder stub; the official content is added in later phases.

### Locale configuration

English is the default locale and is served from the site root (`/OpenDumper/`),
while Japanese is served from `/OpenDumper/ja/`. To express that with
Starlight, the locale table uses a `root` entry with the `en` language tag and
`defaultLocale: 'root'`:

```js
locales: {
  root: { label: 'English', lang: 'en' },
  ja: { label: '日本語', lang: 'ja' },
},
defaultLocale: 'root',
```

This is an intentional deviation from a literal `defaultLocale: 'en'` plus
`locales: { en, ja }`. With that literal configuration, Starlight serves English
under `/en/`, so the site title, language switcher and `hreflang` links point to
`/OpenDumper/en/`, which does not exist when English pages live at the root.
Keeping English at the root was the requirement, so the `root` locale form is
used instead. Japanese pages remain under `src/content/docs/ja/`.

## Notes

- No analytics, trackers, external fonts or third-party logo assets are used.
- Search uses Starlight's built-in Pagefind integration.
- Deployment configuration is outside this directory and is added separately.

## Generated references

The CLI and MCP reference pages and their data files are generated from the
implementation and the design documents:

| Generated file | Source |
| --- | --- |
| `src/data/cli.json` | `target/debug/opendumper --help` for the root command and every subcommand |
| `src/data/mcp.json` | `docs/mcp.md` (design proposals only) |
| `src/content/docs/cli-reference.md`, `src/content/docs/mcp-reference.md` | the JSON files above |
| `src/content/docs/ja/cli-reference.md`, `src/content/docs/ja/mcp-reference.md` | the JSON files above |

`src/data/cli-status.json` is curated by hand from `docs/cli.md` and
`README.md`. The generator fails when a command captured from `--help` has no
status entry, so a new command cannot silently disappear.

Generation builds the Rust CLI, so it needs the Rust toolchain:

```sh
pnpm generate      # rebuild the CLI and regenerate the files
pnpm verify:docs   # regenerate and fail on any diff (CI drift check)
```

`pnpm generate` is deterministic: running it twice produces no diff.
`pnpm build` does not need Rust; it uses the checked-in generated files.

Additional checks:

```sh
pnpm check:i18n     # English/Japanese page parity and frontmatter
pnpm check:links    # internal links/assets in dist/ (run after pnpm build)
pnpm check:machine  # JSON shape, required keys, no local paths or secrets
```

## AI-first documentation

The site is also an information source for AI agents, and none of these artifacts
requires JavaScript:

| Artifact | Purpose |
| --- | --- |
| `public/llms.txt` | Concise, link-rich index following <https://llmstxt.org/> |
| `public/llms-full.txt` | All twelve English documentation pages in one Markdown file |
| `public/machine/cli.json` | Copy of the generated `src/data/cli.json` |
| `public/machine/mcp.json` | Copy of the generated `src/data/mcp.json` |
| `public/machine/version.json` | Version, release date, URLs, platform and status summary |
| `public/machine/releases.json` | Release metadata validated against `CHANGELOG.md` and the release notes |

`src/data/releases.json` is curated by hand. The generator validates it against
`CHANGELOG.md` (version and date) and the release notes (assets, checksums file,
notes URL, what was not provided) and never invents assets.

```sh
pnpm generate:ai   # write the artifacts above
pnpm check:ai      # validate structure, links, JSON, paths and release data
```

Generation is deterministic: it reads repository files only (no network access)
and writes no timestamps, usernames or absolute paths, so running it twice
produces no diff. `check:ai` resolves every site link in `llms.txt` against the
files the build emits (`public/` plus the documentation pages) and, when `dist/`
exists, against the built site.
