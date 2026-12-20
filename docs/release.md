# リリース手順

- 状態: v0.1.0 準備用の手動手順。自動公開 workflow はまだない。
- 原則: タグ作成・GitHub Release 公開は Owner の別途承認後のみ。エージェントは
  マージ・タグ・リリースを承認なしに行わない。
- この手順は Linux x86_64 のポータブル tar.gz を対象とする。

## 1. 承認 SHA の固定 (CR-72)

すべての成果物は、Owner が承認した **完全 SHA** から生成する。ビルド対象・CI 対象・
タグ対象・配布成果物の由来を一致させる。

```sh
APPROVED_SHA=<Owner が承認した 40 桁の完全 SHA>
version=$(awk '/^\[workspace.package\]/{f=1;next} /^\[/{f=0} f && /^version = /{gsub(/[",]/,"",$3);print $3;exit}' Cargo.toml)
export APPROVED_SHA version
test -n "$version"                                # 空ならここで停止

test "$APPROVED_SHA" = "$(git rev-parse HEAD)"                 # 作業 HEAD
test "$APPROVED_SHA" = "$(git rev-parse origin/main)"          # 最新 main
git merge-base --is-ancestor "$APPROVED_SHA" origin/main       # main に存在
test -z "$(git status --porcelain)"                            # 作業ツリー clean
```

- 不一致、または承認 SHA が main に存在しない場合は**作業を停止**し、Owner に報告する。
- PR ブランチで作成した検証用成果物を正式配布物として流用しない。承認 SHA から作り直す。
- 承認後に HEAD が動いた場合は、その SHA は承認対象外として扱う。

## 2. 前提条件

- Owner がリリースを承認している。
- 対象コミットが `main` にあり、Required CI（Rust、MSRV 1.88、cargo deny、
  cargo audit、Analyzers）が全件成功している。
- 独立レビューが完了している。
- `Cargo.toml` の workspace version、`Cargo.lock`、`opendumper --version`、
  `CHANGELOG.md`、`docs/release-notes-<version>.md` が同じバージョンで一致している。
- タグ `v<version>` がまだ存在しない:

```sh
! git rev-parse -q --verify "refs/tags/v$version"          # ローカル
! git ls-remote --exit-code --tags origin "refs/tags/v$version"  # リモート
```

## 3. ローカル検証

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo +1.88 test --workspace --locked          # MSRV 1.88
cargo deny check
cargo audit
tools/analyzers/run.sh --all --format json --base origin/main
```

## 4. ターゲット明示ビルド (CR-69)

ホストと配布ターゲットを明示し、成果物はターゲット別ディレクトリから取得する。

```sh
target=x86_64-unknown-linux-gnu
cargo build --workspace --release --locked --target "$target"
binary="target/$target/release/opendumper"
test -x "$binary"
```

実際のバイナリを検証する（ファイル名だけを信頼しない）:

```sh
file "$binary"                        # ELF 64-bit LSB executable, x86-64
LC_ALL=C readelf -h "$binary" | grep 'Machine:.*Advanced Micro Devices X86-64'
"$binary" --version                   # opendumper <version>
"$binary" --help >/dev/null
```

動的リンク依存関係を記録する:

```sh
ldd "$binary"
objdump -T "$binary" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1
objdump -T "$binary" | grep -o 'GCC_[0-9.]*' | sort -Vu | tail -1
```

- 2026-12-20 時点の実測: `GLIBC_2.39`、`GCC_4.2.0`、依存は `libgcc_s.so.1`、
  `libc.so.6`、`ld-linux-x86-64.so.2`。
- glibc 2.39 は Ubuntu 24.04 以降相当。**これより古い glibc の環境は未検証であり、
  互換性を保証しない**。検証したディストリビューションだけを対応済みと表現する。

## 5. パッケージ生成 (CR-68, CR-70)

`tools/release/package.sh` が以下を一括で行う:

- 承認 SHA・main・clean tree・タグ不存在・バージョン一致の確認
- ターゲット明示ビルドと ELF アーキテクチャ検証
- **毎回新規の一時ステージング**（既存 `dist/` を再利用しない）
- 明示的な許可リストだけを配置（バイナリ、README、LICENSE、CHANGELOG）
- アーカイブ内一覧の完全一致検証と絶対パス・`..` 拒否
- 決定的アーカイブ（名前順、owner 0、mtime はコミット時刻、`gzip -n`）
- `SHA256SUMS`（相対ファイル名）の作成と `sha256sum -c` 検証
- 既存の出力ディレクトリは**上書きせず拒否**
- 異常終了時は一時ステージングを削除し、作成した出力だけを片付ける

```sh
APPROVED_SHA="$APPROVED_SHA" tools/release/package.sh
```

出力:

```text
dist/v<version>-<approved sha の先頭 12 桁>/
  opendumper-<version>-x86_64-unknown-linux-gnu.tar.gz
  SHA256SUMS
```

再実行時は既存ディレクトリを削除せず、別の場所へ移動してから実行する。

`package.sh` は ShellCheck 未導入のため、リリース前に `bash -n` と上記の
異常系（再実行・混入・改変）を手動で確認する。CI 自動化は後続管理とする。

## 6. チェックサム検証 (CR-68)

```sh
dist="dist/v$version-${APPROVED_SHA:0:12}"
( cd "$dist" && sha256sum -c SHA256SUMS )
```

改変検出の確認（成果物を壊さずコピーで行う）:

```sh
tamper=$(mktemp -d)
cp "$dist"/*.tar.gz "$dist"/SHA256SUMS "$tamper/"
printf 'X' | dd of="$tamper/opendumper-$version-x86_64-unknown-linux-gnu.tar.gz" \
    bs=1 seek=100 conv=notrunc status=none
( cd "$tamper" && ! sha256sum -c SHA256SUMS )
rm -rf "$tamper"
```

- **チェックサムが一致しない場合は公開・インストールを中止する。**
- `SHA256SUMS` は成果物と同じディレクトリで、相対ファイル名に対して検証する。

## 7. タグ (CR-72, Owner 承認後)

Owner の承認後に、承認 SHA を指す注釈付きタグを作る。

```sh
git rev-parse -q --verify "refs/tags/v$version" && { echo "tag exists"; exit 1; }
git tag -a "v$version" "$APPROVED_SHA" -m "OpenDumper v$version"
git push origin "v$version"
# 参照先の検証
test "$(git rev-parse "v$version^{commit}")" = "$APPROVED_SHA"
git ls-remote --tags origin "refs/tags/v$version"
```

- 既存タグの付け替え・削除・force push は禁止。
- タグは必ず `main` 上の承認 SHA を指す。

## 8. GitHub Release (CR-68, Owner 承認後)

タグが既に存在することを前提に、`--verify-tag` でタグの自動作成を防ぐ。

```sh
( cd "dist/v$version-${APPROVED_SHA:0:12}" && \
  gh release create "v$version" \
    --verify-tag \
    --title "OpenDumper v$version" \
    --notes-file "$OLDPWD/docs/release-notes-v$version.md" \
    opendumper-$version-x86_64-unknown-linux-gnu.tar.gz \
    SHA256SUMS )
```

- `SHA256SUMS` を必ず Release に添付する。
- Release Notes に既知の制約と対応アーキテクチャを記載する。

## 9. ダウンロード後の検証とインストール (CR-74)

```sh
version=0.1.0                   # 検証する Release に合わせる (単独実行時)
mkdir -p "$HOME/.local/bin"
tmp=$(mktemp -d)
cd "$tmp"
gh release download "v$version" --pattern 'opendumper-*.tar.gz' --pattern SHA256SUMS
sha256sum -c SHA256SUMS          # 不一致なら中止
tar -xzf opendumper-$version-x86_64-unknown-linux-gnu.tar.gz
install -m 755 "opendumper-$version-x86_64-unknown-linux-gnu/bin/opendumper" \
    "$HOME/.local/bin/opendumper"
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) export PATH="$HOME/.local/bin:$PATH" ;; esac
opendumper --version
opendumper --help >/dev/null
opendumper doctor
cd - >/dev/null
rm -rf "$tmp"
```

- `~/.local/bin` が PATH にない場合はシェルの設定（`~/.profile` 等）に追加する。
- 管理者権限は不要。システム全体へのインストールは別途承認が必要。
- `doctor` は光学ドライブへアクセスしない（デバイス読み取りは SKIP される）。

## 10. リリース後の確認

- Release のチェックサムがローカルの `SHA256SUMS` と一致する。
- ダウンロードした tar.gz を新しい HOME で展開・インストールし、`--version` と
  `--help` が動作する。
- `CHANGELOG.md` の `[0.1.0]` の日付を公開日に確定し、`[Unreleased]` を整理する。
- リリースノートの「未リリース」表記を公開状態に合わせる。

## 11. 問題発生時

- 公開済みタグ・成果物は削除・再タグ付けせず、次バージョンで修正する。
- GitHub Release を非公開化する場合も Owner の承認を得る。
- 失敗した作業ディレクトリは再利用せず、承認 SHA から再生成する。
