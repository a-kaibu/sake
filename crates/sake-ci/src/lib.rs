//! 変更から走らせる検査を選び、性能・記録・配る wasm の検査を進める。
//!
//! ここは計算だけで、git・cargo・ファイルに触れるのは同じ crate の実行ファイル `sake-ci`。

pub mod again;
pub mod baseline;
pub mod broken;
pub mod callers;
pub mod change;
pub mod code;
pub mod flux;
pub mod flux_shared;
pub mod guests;
pub mod hourly;
pub mod jobs;
pub mod length;
pub mod map;
pub mod pick;
pub mod proof;
pub mod recorded;
pub mod reach;
pub mod reds;
pub mod repo;
pub mod rustc;
pub mod suite;
pub mod symbol;
mod tables;
pub mod times;
pub mod touched;
mod variant;
pub mod wasm;
