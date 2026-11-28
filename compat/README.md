# 作品ごとの互換設定

ここに置くのは、作品ごとの回避策の設定 (`<名前>.toml`) である。sake の互換層とカーネルは作品を知らず、
回避策は実行の設定 (`sake::run::Options`) の値を変えるだけである。読むのは `crates/sake/src/compat.rs`
(`Profile::parse`・`Profile::apply`)、当てるのは `sake run --compat <設定>` か、製品 (masu) の側である。

```toml
[target]
title = "作品の名前 (人が読むため。照合には使わない)"
sha256 = "実行ファイルの SHA-256 (小文字の 16 進 64 桁)"

[[workaround]]
setting = "speakers"
value = "none"
reason = "なぜ要るか"
condition = "どの使い方で要るか"
verified = "何で確かめたか (試験の名前、記録、実機の出力)"
```

- 対象は実行ファイルの内容 (SHA-256) で決める。名前の違う同じ実行ファイルにも当たり、内容の違う実行
  ファイルには当たらない (当てずに止める)。
- 設定は `setting` と `value` の組で、今あるのは `speakers` (`virtual`・`none`) である。設定を足すときは
  `compat::Setting` に網羅した場合を足し、互換層はその値だけを見る。
- sake-lint の compat-titles が、製品のコードに実行ファイルの名前・ここの作品の名前と SHA-256 が
  現れないこと、実行ファイルを計るのが照合と記録だけであること、ここの設定が全ての欄を持つことを確かめる。
