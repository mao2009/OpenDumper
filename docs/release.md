# リリース手順

- 状態: v0.1.0 準備用の手動手順。自動公開 workflow はまだない。
- 原則: タグ作成・GitHub Release 公開は Owner の別途承認後のみ。エージェントは
  マージ・タグ・リリースを承認なしに行わない。
- この手順は Linux x86_64 のポータブル tar.gz を対象とする。
- 以下の `bash` ブロックは GNU coreutils、git、gh を前提とする。

## 1. 承認 SHA の固定 (CR-72, CR-76, CR-78)

すべての成果物は、Owner が承認した **完全 SHA** から生成する。ビルド対象・CI 対象・
タグ対象・配布成果物の由来を一致させる。短縮 SHA、ブランチ名、タグ名、`HEAD`、
`HEAD~1` などの参照式は受け付けない。

```bash
set -euo pipefail
APPROVED_SHA=<Owner が承認した 40 桁の完全 SHA>
[[ "$APPROVED_SHA" =~ ^[0-9a-f]{40}$ ]] || { echo "APPROVED_SHA must be 40 lowercase hex"; exit 1; }

# 最新の main を取得する。通信・認証失敗はここで停止する。
git fetch --no-tags origin main

version=$(awk '/^\[workspace.package\]/{f=1;next} /^\[/{f=0} f && /^version = /{gsub(/[",]/,"",$3);print $3;exit}' Cargo.toml)
test -n "$version"

git rev-parse --verify "$APPROVED_SHA^{commit}" >/dev/null
test "$APPROVED_SHA" = "$(git rev-parse HEAD)"            # 作業 HEAD
test "$APPROVED_SHA" = "$(git rev-parse origin/main)"     # 最新 main (fetch 後)
git merge-base --is-ancestor "$APPROVED_SHA" origin/main  # main に存在
test -z "$(git status --porcelain)"                       # 作業ツリー clean
export APPROVED_SHA version
```

- 不一致、または承認 SHA が main に存在しない場合は**作業を停止**し、Owner に報告する。
  承認対象を自動的に変更しない。
- `origin/main` が古いままの比較は行わない（必ず `git fetch` 後）。
- PR ブランチで作成した検証用成果物を正式配布物として流用しない。承認 SHA から作り直す。

## 2. バージョンとタグの前提条件

§1 と同じシェルで実行する（`version` と `APPROVED_SHA` を使用する）。

```bash
set -euo pipefail
grep -q "^## \[$version\]" CHANGELOG.md
test -f "docs/release-notes-v$version.md"
! git rev-parse -q --verify "refs/tags/v$version"
# リモートタグ: 0 = 存在 (停止), 2 = 不存在 (続行), その他 = 通信異常 (停止)
status=0
tools/release/check-remote-tag.sh "$version" "$APPROVED_SHA" || status=$?
case $status in
    2) : ;;
    0) echo "tag v$version already exists"; exit 1 ;;
    *) echo "cannot verify remote tag"; exit 1 ;;
esac
```

`tools/release/package.sh` は workspace version と `opendumper --version` の一致、
`CHANGELOG.md` の該当セクション、Release Notes ファイルの存在を確認する。
`Cargo.lock` は `--locked` ビルドで固定される。

## 3. ローカル検証

```bash
set -euo pipefail
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo +1.88 test --workspace --locked          # MSRV 1.88
cargo deny check
cargo audit
tools/analyzers/run.sh --all --format json --base origin/main
```

`cargo deny` / `cargo audit` がローカルにない場合は、その事実を記録し、
Required CI の結果と混同しない。

## 4. ターゲット明示ビルドと glibc 検査 (CR-69, CR-82)

`tools/release/package.sh` が以下を実施する。

- ホストと `x86_64-unknown-linux-gnu` の一致確認
- 毎回新規の `--target-dir` へのビルド（既存 `target/` や `CARGO_TARGET_DIR` を使わない）
- `target/<target>/release/opendumper` 相当（新規ビルド先）からの成果物取得
- ELF 64-bit LSB / Machine `Advanced Micro Devices X86-64` の検証
- `--version` が workspace version と一致することの確認
- **必要な GLIBC シンボルバージョンの最大値が 2.39 を超えたら拒否**。
  検査コマンド失敗・解析不能時も停止する。
- `ldd` の動的依存と、rustc/cargo のバージョンを記録

参考コマンド:

```bash
set -euo pipefail
target=x86_64-unknown-linux-gnu
LC_ALL=C readelf -h target/$target/release/opendumper | grep Machine
ldd target/$target/release/opendumper
objdump -T target/$target/release/opendumper | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1
```

2026-12-20 時点の実測: 最大 `GLIBC_2.39`、依存は `libgcc_s.so.1`、`libc.so.6`、
`ld-linux-x86-64.so.2`。glibc 2.39 未満の環境は動作できず、他のディストリビューションは
**未検証**である。互換性を保証しない。musl 対応・クロスビルド・下限引き下げは対象外。

## 5. パッケージ生成 (CR-68, CR-70, CR-77)

```bash
set -euo pipefail
APPROVED_SHA="$APPROVED_SHA" tools/release/package.sh
```

出力:

```text
dist/v<version>-<approved sha の先頭 12 桁>/
  opendumper-<version>-x86_64-unknown-linux-gnu.tar.gz
  SHA256SUMS
```

- 新規の一時ステージングに明示的な許可リスト（バイナリ、README、LICENSE、
  CHANGELOG）だけを配置する。既存 `dist/` を再利用しない。
- アーカイブ内容の一覧を検証し、古い成果物・不要ファイル・秘密情報・実媒体由来
  データの混入を防ぐ。
- 既存出力ディレクトリは上書き・削除せず拒否する。再実行時は別の場所へ移す。
- ビルド・ステージングは異常終了時に削除する。
- 決定的アーカイブ（名前順、owner 0、mtime はコミット時刻、`gzip -n`）。

`package.sh` は ShellCheck 未導入のため、リリース前に `bash -n` と異常系
（再実行・混入・改変・決定性）を手動で確認する。CI 自動化は後続管理とする。

## 6. チェックサム検証 (CR-68, CR-80)

```bash
set -euo pipefail
dist="dist/v$version-${APPROVED_SHA:0:12}"
( cd "$dist" && sha256sum -c --strict SHA256SUMS )
```

改変検出の確認（成果物を壊さずコピーで行う）:

```bash
set -euo pipefail
dist="dist/v$version-${APPROVED_SHA:0:12}"
tamper=$(mktemp -d)
trap 'rm -rf "$tamper"' EXIT
cp "$dist"/*.tar.gz "$dist"/SHA256SUMS "$tamper/"
printf 'X' | dd of="$tamper/opendumper-$version-x86_64-unknown-linux-gnu.tar.gz" \
    bs=1 seek=100 conv=notrunc status=none
! ( cd "$tamper" && sha256sum -c --strict SHA256SUMS )
echo "tamper detected"
```

- **チェックサムが一致しない場合は公開・インストールを中止する。**
- `SHA256SUMS` は成果物と同じディレクトリで、相対ファイル名に対して検証する。

## 7. タグ (CR-72, CR-81, CR-83, Owner 承認後)

Owner の承認後に、承認 SHA を指す注釈付きタグを作る。

```bash
set -euo pipefail
# 作成前は「リモートに存在しない」(exit 2) だけを許可する。
status=0
tools/release/check-remote-tag.sh "$version" "$APPROVED_SHA" || status=$?
case $status in
    2) : ;;
    0) echo "tag already exists"; exit 1 ;;
    *) echo "cannot verify remote tag"; exit 1 ;;
esac
git tag -a "v$version" "$APPROVED_SHA" -m "OpenDumper v$version"
git push origin "v$version"
# 参照先の検証: 注釈付きタグは peeled commit を承認 SHA と比較する。
test "$(git rev-parse "v$version^{commit}")" = "$APPROVED_SHA"
tools/release/check-remote-tag.sh "$version" "$APPROVED_SHA"
```

- 既存タグの付け替え・削除・force push は禁止。
- タグは必ず `main` 上の承認 SHA を指す。
- `check-remote-tag.sh` の終了コード: 0 = 一致、2 = 不存在、1 = 通信異常または不一致。

## 8. GitHub Release (CR-68, CR-83, Owner 承認後)

Release 作成の直前にタグの参照先を再確認する。

```bash
set -euo pipefail
tools/release/check-remote-tag.sh "$version" "$APPROVED_SHA"   # 0 以外は停止
( cd "dist/v$version-${APPROVED_SHA:0:12}" && sha256sum -c --strict SHA256SUMS && \
  gh release create "v$version" \
    --verify-tag \
    --title "OpenDumper v$version" \
    --notes-file "$OLDPWD/docs/release-notes-v$version.md" \
    opendumper-$version-x86_64-unknown-linux-gnu.tar.gz \
    SHA256SUMS )
```

- `SHA256SUMS` を必ず Release に添付する。
- `--verify-tag` により、存在しないタグを勝手に作らせない。

## 9. ダウンロード・検証・インストール (CR-74, CR-80, CR-84, CR-87)

一般ユーザー向けのワンコマンドインストールは `install.sh` が提供する
(`docs/installation.md`)。この節は手動での検証手順として残す。

以下のブロックは Bash 専用で、失敗時に後続処理を行わない（`set -euo pipefail`）。
`archive` が `SHA256SUMS` に含まれることを確認し、検証成功後だけインストールする。
インストールは一時ファイルに書いてから `mv` するため、失敗時に既存バイナリは変わらない。

<!-- install-procedure-start -->
```bash
set -euo pipefail
version=0.1.0                   # 検証する Release に合わせる
archive="opendumper-$version-x86_64-unknown-linux-gnu.tar.gz"
sums=SHA256SUMS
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
# 同じファイルシステム上に一意な一時名で置き、実行確認後にだけ置換する。
staged=$(mktemp "$HOME/.local/bin/.opendumper.XXXXXX")
install -m 755 "$src" "$staged"
"$staged" --version | grep -qx "opendumper $version"   # 実行不能・非ゼロ・不一致は中止
"$staged" --help >/dev/null                            # 非ゼロは中止
mv "$staged" "$HOME/.local/bin/opendumper"            # すべて成功した後だけ置換
staged=""
trap - EXIT
rm -rf "$extract"
```
<!-- install-procedure-end -->

- `~/.local/bin` が PATH にない場合はシェルの設定（`~/.profile` 等）に追加する。
- 管理者権限は不要。システム全体へのインストールは別途承認が必要。
- `doctor` は光学ドライブへアクセスしない（デバイス読み取りは SKIP）。

### ソースからのインストール (CR-87)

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

## 10. 公開日と公開状態 (CR-85)

- 公開状態の正本は **GitHub Release** とする。配布物に含まれる README /
  CHANGELOG / Release Notes は、公開前後で意味が変わらない文言にする。
- v0.1.0 の日付は Owner が裁定した **2026-12-21 (JST)** である。日付は公開完了の
  証明ではない。公開日を過ぎた場合は日付を遡及変更せず、Owner に報告する。
- 正式公開日、成果物生成対象 SHA、タグ、Release の承認手順 (§1, §7, §8) は
  引き続き必須である。
- タグの内容と Release Notes の記載が矛盾する場合は公開しない。

## 11. リリース後の確認

- Release のチェックサムがローカルの `SHA256SUMS` と一致する。
- ダウンロードした tar.gz を新しい HOME で展開・インストールし、`--version` と
  `--help` が動作する。
- `CHANGELOG.md` の日付と公開状態を確定し、`[Unreleased]` を整理する。

## 12. 問題発生時

- 公開済みタグ・成果物は削除・再タグ付けせず、次バージョンで修正する。
- GitHub Release を非公開化する場合も Owner の承認を得る。
- 失敗した作業ディレクトリは再利用せず、承認 SHA から再生成する。
- 不完全な `dist/` ディレクトリは正式公開に使用しない（Issue #41 の後続管理）。
