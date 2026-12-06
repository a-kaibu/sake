//! sake-bench: 性能を数で守るゲート。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`scenarios`] | シナリオ (試験のゲスト × 実行器) と、その数の測り方 |
//! | [`tally`] | ホストの境界の呼び出しと運んだバイトを数えるホスト |
//! | [`table`] | 計数の表 (docs/perf-counts.tsv) と照らし合わせ |
//!
//! 時間ではなく、決まった入力から決まる数 (ゲストの命令・ホストの CPU の命令・確保・翻訳・参照実行器へ
//! 落ちた理由・ホストの境界・段と kome の操作の回数) で退行を見る。使い方は docs/bench.md。

pub mod scenarios;
pub mod table;
pub mod tally;

#[cfg(test)]
mod tests;
