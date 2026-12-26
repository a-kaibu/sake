//! sake prof: sake と kome のプロファイラー。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`cli`] | コマンドの引数 |
//! | [`report`] | 記録の読み方: 枠の名前ごとの表 (top)、畳んだ連なり (folded)、二つの記録の比較 (diff) |
//! | [`flame`] | フレームグラフの HTML |
//! | [`alloc`] | 確保を数える大域のアロケータ |
//! | [`args`] | 実行ファイルの引数の読み取り |
//! | [`triage`] | AI が次の一手を決めるための少ない語数の JSON (止まった所・次に実装する API・遅い所) |
//! | [`summary`] | 機械で読む要約 (終わり方と数) と、二つの記録の数の比較 |
//! | [`page`] | 一目で読む HTML のレポート (時系列・止まった所・実装していない import・熱いブロック) |
//! | [`mirror`] | 体験版の目録 (manifest.json) を引いて、体験版を落として確かめて展開する |
//!
//! 計測点と記録の形式は sake-meter にある。`sake prof run` は sake のネイティブのホストで実行し
//! (参照実行器か、翻訳したブロックを wasmi で動かす統括)、Node (V8) の記録は node/prof.mjs が同じ
//! 形式で書く。どちらの記録も `top`・`folded`・`flame`・`diff` で読む。使い方は docs/profiler.md。

pub mod alloc;
pub mod args;
pub mod cli;
pub mod command;
mod fetch;
pub mod flame;
pub mod mirror;
pub mod page;
pub mod report;
mod shots;
pub mod summary;
pub mod triage;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_page;
