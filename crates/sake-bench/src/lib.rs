//! sake-bench: 性能を数で守るゲート。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`codegen`] | 生成した命令の数: 決まった命令の列の Guest SSA と最適化の段の Wasm を種類ごとに数え、生成物を docs/codegen に記録する |
//! | [`scenarios`] | シナリオ (試験のゲスト × 実行器) と、その数の測り方 |
//! | [`synth`] | 性能契約のためにその場で組み立てる実行ファイル (回数だけ違う対) |
//! | [`contracts`] | 性能契約: 測った数の間で成り立つべき関係 (定常で確保しない、一度だけ写す、…) と診断 |
//! | [`tally`] | ホストの境界の呼び出しと運んだバイトを数えるホスト |
//! | [`table`] | 計数の表 (docs/perf-counts.tsv) と照らし合わせ |
//!
//! 時間ではなく、決まった入力から決まる数 (ゲストの命令・ホストの CPU の命令・確保・翻訳・参照実行器へ
//! 落ちた理由・ホストの境界・段と kome の操作の回数) で退行を見る。使い方は docs/perf.md。

pub mod codegen;
pub mod command;
pub mod contracts;
pub mod scenarios;
pub mod synth;
pub mod table;
pub mod tally;

#[cfg(test)]
mod tests;
