//! sake-prof: sake と kome のプロファイラー。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`cli`] | コマンドの引数 |
//! | [`report`] | 記録の読み方: 枠の名前ごとの表 (top)、畳んだ連なり (folded)、二つの記録の比較 (diff) |
//! | [`flame`] | フレームグラフの HTML |
//! | [`alloc`] | 確保を数える大域のアロケータ |
//!
//! 計測点と記録の形式は sake-meter にある。`sake-prof run` は sake のネイティブのホストで実行し
//! (参照実行器か、翻訳したブロックを wasmi で動かす統括)、Node (V8) の記録は node/prof.mjs が同じ
//! 形式で書く。どちらの記録も `top`・`folded`・`flame`・`diff` で読む。使い方は docs/profiler.md。

pub mod alloc;
pub mod cli;
pub mod flame;
pub mod report;

#[cfg(test)]
mod tests;
