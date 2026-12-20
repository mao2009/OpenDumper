# リリース手順

- 状態: v0.1.0 準備用の手動手順。自動リリース workflow はまだない。
- 原則: タグ作成・GitHub Release 公開は Owner の別途承認後のみ。エージェントは
  マージ・タグ・リリースを承認なしに行わない。

## 1. 前提条件

- Owner がリリースを承認している。
- 対象コミットが `main` にあり、Required CI（Rust、MSRV 1.88、cargo deny、
  cargo audit、Analyzers）が全件成功している。
- 独立レビューが完了している。
- `Cargo.toml` の workspace version、`CHANGELOG.md`、
  `docs/release-notes-<version>.md` が対象バージョンで一致している。
- 作業ツリーが clean で、`origin/main` と HEAD が一致している。

バージョンは `Cargo.toml` の `[workspace.package] version` で一元管理する。
変更時は `cargo build` で `Cargo.lock` も更新し、同じコミットに含める。

## 2. ローカル検証

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
tools/analyzers/run.sh --all --format json --base origin/main
```

## 3. 配布成果物の作成

`docs/distribution.md` のポータブル構成に従う。

```sh
target=x86_64-unknown-linux-gnu
version=0.1.0
name=opendumper-$version-$target
mkdir -p dist/$name/bin dist/$name/share/doc/opendumper
install -m 755 target/release/opendumper dist/$name/bin/opendumper
cp README.md LICENSE CHANGELOG.md dist/$name/share/doc/opendumper/
tar -C dist -czf dist/$name.tar.gz $name
sha256sum dist/$name.tar.gz > dist/$name.tar.gz.sha256
```

成果物: バイナリ tar.gz、`SHA256SUMS`、Release Notes、`LICENSE`。
SBOM・署名・deb/rpm は未整備（後続）。

## 4. タグと GitHub Release（Owner 承認後）

```sh
git tag -a v$version -m "OpenDumper v$version"
git push origin v$version
gh release create v$version dist/$name.tar.gz \
  --title "OpenDumper v$version" \
  --notes-file docs/release-notes-v$version.md
```

- 既存タグの付け替え・force push は禁止。
- タグは `main` の完全 SHA に対して作成する。

## 5. リリース後の確認

- Release のチェックサムがローカルの `SHA256SUMS` と一致する。
- ダウンロードした tar.gz を別ディレクトリで展開し、`opendumper --version`
  と `opendumper doctor` が動作する。
- `CHANGELOG.md` の `[Unreleased]` を次バージョン用に整理する。

## 6. 問題発生時

- 公開済みタグ・成果物は削除・再タグ付けせず、`v0.1.1` で修正する。
- GitHub Release を非公開化する場合も Owner の承認を得る。
