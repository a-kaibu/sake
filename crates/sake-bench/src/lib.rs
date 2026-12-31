//! sake-bench: 性能を数で守るゲート。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`codegen`] | 生成した命令の数: 決まった命令の列の Guest SSA と最適化の段の Wasm を種類ごとに数え、生成物の一覧を作る |
//! | [`scenarios`] | シナリオ (試験のゲスト × 実行器) と、その数の測り方 |
//! | [`synth`] | 性能契約のためにその場で組み立てる実行ファイル (回数だけ違う対) |
//! | [`contracts`] | 性能契約: 測った数の間で成り立つべき関係 (定常で確保しない、一度だけ写す、…) と診断 |
//! | `report` | 破れた契約の出し方 |
//! | `sites` | 回数とともに増えた確保の場所 (DHAT) |
//! | [`tally`] | ホストの境界の呼び出しと運んだバイトを数えるホスト |
//! | [`table`] | 計数の表と、変更前を測った表との照らし合わせ (増えれば落ちる) |
//! | [`waivers`] | 理由つきで認めた増加の行 |
//!
//! 時間ではなく、決まった入力から決まる数 (ゲストの命令・ホストの CPU の命令・確保・翻訳・参照実行器へ
//! 落ちた理由・ホストの境界・段と kome の操作の回数) で退行を見る。使い方は docs/perf.md。

pub mod codegen;
pub mod command;
pub mod contracts;
mod report;
pub mod scenarios;
mod sites;
pub mod synth;
pub mod table;
pub mod tally;
pub mod waivers;

#[cfg(test)]
mod tests;
