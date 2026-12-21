---
title: "ダウンロード"
description: "Linux x86_64 向け OpenDumper v0.1.0 のダウンロード、チェックサム検証、インストール手順。"
---

OpenDumper v0.1.0 は Linux x86_64 向けの CLI です。バイナリ配布物は GitHub Releases で公開される
ポータブルアーカイブで、チェックサムファイルが併せて公開されます。

- [すべてのリリース](https://github.com/mao2009/OpenDumper/releases)
- [v0.1.0 リリース](https://github.com/mao2009/OpenDumper/releases/tag/v0.1.0)

## v0.1.0 の成果物

| 成果物 | 用途 |
| --- | --- |
| `opendumper-0.1.0-x86_64-unknown-linux-gnu.tar.gz` | `bin/opendumper` を含むポータブルアーカイブ |
| `SHA256SUMS` | リリース成果物の SHA-256 チェックサム |

v0.1.0 では次を提供していません: deb パッケージ、rpm パッケージ、暗号署名、SBOM、
crates.io パッケージ、Windows 向けビルド、macOS 向けビルド、x86_64 以外のアーキテクチャ。
v0.1.0 の GitHub Release で公開されている成果物は、上の表の 2 つだけです。

:::caution[glibc の要件]
ビルド済みバイナリは Linux x86_64 で **glibc 2.39 以上**を必要とします。古い glibc では読み込めません。
他の Linux ディストリビューションは未検証です。開発と検証は Zorin OS 18.2 x86_64 で行いました。
:::

## ワンコマンドインストール

インストーラーはプラットフォームを判定し、最新の安定版リリースの SHA-256 チェックサムを検証して、
`sudo` なしで `$HOME/.local/bin` へ配置します。

```sh
curl -fsSL https://mao2009.github.io/OpenDumper/install.sh | sh
```

バージョン固定、更新、アンインストール、依存関係、トラブルシューティングは
[インストール](/OpenDumper/ja/install/) を参照してください。以下の手動手順は v0.1.0 リリースノートの
検証済み手順のまま残しています。

## ビルド済みバイナリのインストール

以下の手順は v0.1.0 リリースノートに記載された検証済みのインストール手順です。最初の失敗で停止し、
チェックサム、展開、ステージング、バージョン確認がすべて成功した後にだけ既存のバイナリを置き換えます。
例では GitHub CLI (`gh`) で成果物をダウンロードしています。Releases ページからダウンロードする場合は
`gh release download` の行だけを省略し、`set -euo pipefail` を有効にし `version` を設定する行は
残してください。

```bash
set -euo pipefail
version=0.1.0                   # 検証する Release に合わせる
archive="opendumper-$version-x86_64-unknown-linux-gnu.tar.gz"
sums=SHA256SUMS
gh release download "v$version" --repo mao2009/OpenDumper --pattern "$archive" --pattern "$sums"
test -f "$archive"             # ダウンロード済みであること
test -f "$sums"                # SHA256SUMS 欠落は中止
pattern=${archive//./\\.}       # 正規表現のメタ文字をエスケープ
grep -E "^[0-9a-f]{64}  ${pattern}\$" "$sums" | sha256sum -c --strict -
extract=$(mktemp -d)
staged=""
cleanup() { [ -z "$staged" ] || rm -f "$staged"; rm -rf "$extract"; }
trap cleanup EXIT
tar -xzf "$archive" -C "$extract"                # 展開失敗は中止
src="$extract/opendumper-$version-x86_64-unknown-linux-gnu/bin/opendumper"
test -x "$src"
mkdir -p "$HOME/.local/bin"
# 同じファイルシステム上に一意な一時名で置き、
# 実行確認後にだけ置換する。
staged=$(mktemp "$HOME/.local/bin/.opendumper.XXXXXX")
install -m 755 "$src" "$staged"
"$staged" --version | grep -qx "opendumper $version"   # 実行不能・非ゼロ・不一致は中止
"$staged" --help >/dev/null                            # 非ゼロは中止
mv "$staged" "$HOME/.local/bin/opendumper"            # すべて成功した後だけ置換
staged=""
trap - EXIT
rm -rf "$extract"
```

`~/.local/bin` が `PATH` に含まれていない場合は、シェルの設定で追加してください。このユーザー単位の
インストールに root 権限は不要です。

## ソースからのビルド

ビルドには Rust 1.88 以上 (MSRV、Rust Edition 2024) と、プラットフォームバックエンド用の Linux が
必要です。

```bash
set -euo pipefail
target=x86_64-unknown-linux-gnu
version=$(awk '/^\[workspace.package\]/{f=1;next} /^\[/{f=0} f && /^version = /{gsub(/[",]/,"",$3);print $3;exit}' Cargo.toml)
cargo build --release --locked --target "$target"
mkdir -p "$HOME/.local/bin"
staged=$(mktemp "$HOME/.local/bin/.opendumper.XXXXXX")
trap 'rm -f "$staged"' EXIT
install -m 755 "target/$target/release/opendumper" "$staged"
"$staged" --version | grep -qx "opendumper $version"
"$staged" --help >/dev/null
mv "$staged" "$HOME/.local/bin/opendumper"
trap - EXIT
"$HOME/.local/bin/opendumper" --version
```

## 実行時の依存関係

OpenDumper は cdrdao と toc2cue を同梱しません。ディストリビューションのパッケージマネージャーで
別途導入してください。

- `dump` には **cdrdao 1.2.x** が必要です。
- `dump --format bin-cue` には **toc2cue** (cdrdao パッケージに含まれる) が必要です。

```sh
# Debian/Ubuntu の例
sudo apt install cdrdao
```

ドライブの権限と最初の吸い出しは[はじめに](/OpenDumper/ja/getting-started/)、完全なリリース説明は
[v0.1.0 リリースノート (英語)](https://github.com/mao2009/OpenDumper/blob/main/docs/release-notes-v0.1.0.md)
を参照してください。
