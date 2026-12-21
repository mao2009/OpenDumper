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

### Lockfile format

`pnpm-lock.yaml` is a two-document YAML file under pnpm 12.30.1 (measured
during the Issue #49 audit). Because `packageManager` is pinned, document 1
describes pnpm self-management and document 2 is the project lockfile.
`pnpm install --frozen-lockfile` works with pnpm 12.30.1. Keep
`packageManager` and do not regenerate the lockfile with an older pnpm.

## Commands

```sh
pnpm install    # install dependencies
pnpm dev        # development server at http://localhost:4321/OpenDumper/
pnpm check      # generate reference pages, then TypeScript/Astro diagnostics
pnpm build      # generate build outputs, then static build into dist/
pnpm preview    # serve the built site locally
```

`pnpm build` runs its `prebuild` step (`generate:pages` then `generate:ai`)
before `astro build`, so it works from a clean checkout with no generated files
present. It needs Node.js and pnpm only, not the Rust toolchain. Because
`astro.config.mjs` sets `base: '/OpenDumper'`, local URLs and generated asset
URLs include that prefix.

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

The sidebar has twelve entries per locale (English and Japanese): Home,
Download, Getting Started, CLI Reference, MCP Reference, Supported Formats,
Compatibility, Architecture, Roadmap, Changelog, Contributing and License. Ten
of these are hand-written pages in each locale, and the remaining two per locale
(CLI Reference and MCP Reference) are generated from the JSON under
`src/data/` by `pnpm generate:pages`.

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
- Deployment runs in GitHub Actions; see [Deployment](#deployment).

## Deployment

The website is deployed to GitHub Pages by `.github/workflows/pages.yml`;
`.github/workflows/website.yml` only verifies pull requests and main pushes.

### How a deployment runs

- `pages.yml` runs on pushes to `main` (for changes under `website/`,
  `crates/`, `docs/`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock` or the workflow
  itself) and on `workflow_dispatch`.
- The `build` job re-runs the verification chain from `website.yml`:
  `pnpm check`, `pnpm generate`, `pnpm verify:docs`, `pnpm generate:ai`, a
  stale-generated-file check (`git diff --exit-code -- website`),
  `pnpm build`, `pnpm check:links`, `pnpm check:i18n`, `pnpm check:machine`,
  `pnpm check:ai` and `pnpm check:determinism`.
- The `deploy` job has `if: github.ref == 'refs/heads/main'`, so a manual
  dispatch from any other branch builds and verifies but does not deploy.
- The `github-pages` environment has a custom branch policy limited to `main`
  (verified read-only during Issue #49).
- The Pages source is "GitHub Actions", not a branch, and there is no custom
  domain. The site is served from <https://mao2009.github.io/OpenDumper/>.

### Failure behavior

- If `build` fails, `deploy` does not run and the currently published site
  stays in place.
- If `deploy` fails, the previous successful deployment keeps serving.

### Recovery and rollback

- Inspect the failed run in the Actions tab and the deployment history of the
  `github-pages` environment (Settings > Environments, or Settings > Pages).
- The safe rollback is to revert the offending commit on `main` and push:
  `git revert <sha>`, then `git push`. The push rebuilds and redeploys the
  reverted state. Do not force-push `main` or edit the deployed artifact.
- A `workflow_dispatch` run from a non-`main` branch builds but does not
  deploy, so it cannot be used to publish.
- Concurrency is the `pages` group with `cancel-in-progress: false`. A new run
  waits for the running one; if a run is stuck, cancel it in the Actions UI
  before starting another deployment.

### Post-deploy verification

```sh
curl -fsSI https://mao2009.github.io/OpenDumper/
curl -fsS https://mao2009.github.io/OpenDumper/machine/version.json
```

The first request must return the site and the second must report the expected
version.

The anonymous end-to-end check is `scripts/check-published.mjs`:

```sh
cd website
pnpm check:published
# or with explicit options:
node scripts/check-published.mjs --base https://mao2009.github.io/OpenDumper/ \
  --timeout 15000 --retries 2 --max-requests 100 --delay 1000
```

It fetches the home pages, all 12 English and 12 Japanese pages, `llms.txt`,
`llms-full.txt`, the four `machine/*.json` documents and `sitemap-index.xml`,
and expects 404 for a deliberately missing page and `/404.html`. It uses a
plain anonymous fetch (no credentials, `redirect: 'manual'`, user agent
`OpenDumper-docs-check/1.0`) and requests sequentially with a delay. It rejects
a cross-host or outside-`/OpenDumper/` redirect, checks the status, content
type and a non-empty body, parses the JSON, and verifies that `version.json`
matches the `Cargo.toml` version and that `mcp.json` still says
`not_implemented`. It reports every URL and the first failure and exits 1 on
failure; a 429 is reported as a skip, never as success. It is not part of CI
or the build.

### Permissions and approval

- The workflow sets `contents: read`; the `build` job uses that.
- The `deploy` job adds `pages: write` and `id-token: write`.
- The `github-pages` environment, as verified read-only during Issue #49, has
  only a branch policy limited to `main`. Owner approval before merge is a
  process requirement (see `AGENTS.md`), not a configured reviewer rule on the
  environment.
- No repository secrets are used.

### Changing the site origin or base path

The origin and base path are repeated in several files. Change them together:

- `astro.config.mjs` (`site`, `base`)
- `scripts/generate-ai.mjs` (`SITE_ORIGIN`, `BASE_PATH`)
- `scripts/check-ai.mjs` (`SITE_ORIGIN`, `BASE_PATH`)
- `scripts/check-links.mjs` (`SITE_ORIGIN`, `BASE`)
- absolute internal links in `src/content/docs/**` (they start with
  `/OpenDumper/`)
- this README

Then run `pnpm build` and all the checks before pushing.

### Caches and artifacts

- `actions/setup-node` caches pnpm's store keyed on `website/pnpm-lock.yaml`.
- `Swatinem/rust-cache` caches Rust build outputs used by `pnpm generate`.
- `website.yml` uploads `website-dist` with `retention-days: 7`.
- Cache or artifact problems are not a reason to skip checks: escalate to the
  Owner (or open an Issue) instead of silently changing the workflow.

## Generated references

Some files are tracked sources and some are generated build outputs. The
tracked files are the inputs to generation and are reviewed in pull requests:

| Tracked file | Source |
| --- | --- |
| `src/data/cli.json` | `target/debug/opendumper --help` for the root command and every subcommand |
| `src/data/mcp.json` | `docs/mcp.md` (design proposals only) |
| `src/data/cli-status.json` | curated by hand from `docs/cli.md` and `README.md` |
| `src/data/releases.json` | curated release metadata |
| `src/content/docs/**` | hand-written pages (everything except the four reference pages) |
| `scripts/**` | the generators and checks |

The following are build outputs. They are listed in `.gitignore` and are never
committed:

| Generated output | Produced by |
| --- | --- |
| `src/content/docs/cli-reference.md`, `src/content/docs/mcp-reference.md` | `pnpm generate:pages` |
| `src/content/docs/ja/cli-reference.md`, `src/content/docs/ja/mcp-reference.md` | `pnpm generate:pages` |
| `public/llms.txt`, `public/llms-full.txt`, `public/machine/*.json` | `pnpm generate:ai` |

`src/data/cli-status.json` is curated by hand from `docs/cli.md` and
`README.md`. The generator fails when a command captured from `--help` has no
status entry, so a new command cannot silently disappear.

Regeneration commands:

```sh
pnpm generate      # rebuild the Rust CLI and refresh src/data JSON + pages (needs Rust)
pnpm generate:pages # render the 4 reference pages from checked-in JSON (no Rust)
pnpm generate:ai   # write llms.txt, llms-full.txt and public/machine/*.json
pnpm verify:docs   # regenerate and fail on any diff (CI drift check)
```

`pnpm generate` is deterministic: running it twice produces no diff. The
checked-in JSON is the contract between the Rust-dependent and Rust-free steps,
so `pnpm build` and `pnpm check` work without the Rust toolchain.

Additional checks:

```sh
pnpm check:i18n     # English/Japanese page parity and frontmatter
pnpm check:links    # internal links/assets in dist/ (run after pnpm build)
pnpm check:machine  # JSON shape, required keys, no local paths or secrets
pnpm check:determinism # regeneration is byte-identical (no Rust needed)
```

The page-based checks read the generated reference pages and AI artifacts.
From a clean checkout run `pnpm generate:pages && pnpm generate:ai` (or
`pnpm build`) first.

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

The two `llms` files and `public/machine/` are generated build outputs (see
above); run `pnpm generate:ai` after changing any page or `src/data` JSON.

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
exists, against the built site. `check:determinism` hashes the 4 reference pages,
the two `llms` files and the four `machine/*.json` documents, re-runs
`generate-pages.mjs` and `generate-ai.mjs`, and fails if any file changed.

## Next release checklist

For a new version, update these files in one pull request, in this order:

1. `Cargo.toml` - the `[workspace.package] version`.
2. `CHANGELOG.md` - a `## [<version>] - <date>` heading.
3. `docs/release-notes-v<version>.md` - the release statement.
4. `website/src/data/releases.json` - the release entry (tag, platform,
   assets, checksums file, notes URLs and `not_provided`). It is the authority
   for release metadata; never invent an asset.
5. `website/src/content/docs/download.md` and `ja/download.md` - assets, the
   install snippet and the not-provided list. Every `not_provided` entry must
   appear on both pages.
6. `website/src/content/docs/index.md` (and `ja/index.md`) - the Home download
   button and the status text.

Then regenerate and verify. Never edit a generated output by hand:

```sh
cd website
pnpm generate:ai
pnpm build
pnpm check:ai
pnpm check:machine
pnpm check:determinism
pnpm check:links
pnpm check:i18n
```

`check:ai` fails when `Cargo.toml`, `CHANGELOG.md`, `releases.json` and
`machine/version.json` disagree on the version, when a Download page misses a
`not_provided` entry, or when a current-release page still names an older
version.
