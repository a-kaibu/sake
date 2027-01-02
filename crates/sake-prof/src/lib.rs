//! sake prof: sake と kome のプロファイラー。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`cli`] | コマンドの引数 |
//! | [`alloc`] | 確保を数える大域のアロケータ |
//! | [`args`] | 実行ファイルの引数の読み取り |
//!
//! 記録の読み方 (top・folded・flame・report・summary・triage・diff) は sake-report、体験版の目録と取得は sake-mirror。
//!
//! 計測点と記録の形式は sake-meter にある。`sake prof run` は sake のネイティブのホストで実行し
//! (参照実行器か、翻訳したブロックを wasmi で動かす統括)、Node (V8) の記録は node/prof.mjs が同じ
//! 形式で書く。どちらの記録も `top`・`folded`・`flame`・`diff` で読む。使い方は docs/profiler.md。

pub mod alloc;
pub mod args;
pub mod cli;
pub mod command;
mod shots;

#[cfg(test)]
mod tests;
