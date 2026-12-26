// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

/**
 * GitHub Pages project site: the repository is served from
 * https://mao2009.github.io/OpenDumper/.
 */
export default defineConfig({
  site: 'https://mao2009.github.io',
  base: '/OpenDumper',
  integrations: [
    starlight({
      title: 'OpenDumper',
      description:
        'Official website for OpenDumper, an open-source optical disc preservation tool.',
      // English is served from the site root, so it is the `root` locale with
      // the `en` language tag. See website/README.md for why this differs from
      // a literal `defaultLocale: 'en'` configuration.
      defaultLocale: 'root',
      locales: {
        root: { label: 'English', lang: 'en' },
        ja: { label: '日本語', lang: 'ja' },
      },
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/mao2009/OpenDumper',
        },
      ],
      sidebar: [
        {
          label: 'Home',
          slug: 'index',
          translations: { ja: 'ホーム' },
        },
        {
          label: 'Download',
          slug: 'download',
          translations: { ja: 'ダウンロード' },
        },
        {
          label: 'Install',
          slug: 'install',
          translations: { ja: 'インストール' },
        },
        {
          label: 'Getting Started',
          slug: 'getting-started',
          translations: { ja: 'はじめに' },
        },
        {
          label: 'CLI Reference',
          slug: 'cli-reference',
          translations: { ja: 'CLI リファレンス' },
        },
        {
          label: 'MCP Reference',
          slug: 'mcp-reference',
          translations: { ja: 'MCP リファレンス' },
        },
        {
          label: 'Supported Formats',
          slug: 'supported-formats',
          translations: { ja: '対応フォーマット' },
        },
        {
          label: 'Compatibility',
          slug: 'compatibility',
          translations: { ja: '互換性' },
        },
        {
          label: 'Architecture',
          slug: 'architecture',
          translations: { ja: 'アーキテクチャ' },
        },
        {
          label: 'Roadmap',
          slug: 'roadmap',
          translations: { ja: 'ロードマップ' },
        },
        {
          label: 'Changelog',
          slug: 'changelog',
          translations: { ja: '変更履歴' },
        },
        {
          label: 'Contributing',
          slug: 'contributing',
          translations: { ja: 'コントリビューション' },
        },
        {
          label: 'License',
          slug: 'license',
          translations: { ja: 'ライセンス' },
        },
      ],
      // Starlight's built-in Pagefind search; no extra dependency.
      pagefind: true,
      customCss: ['./src/styles/custom.css'],
    }),
  ],
});
