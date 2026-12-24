//! 変更から、走らせる検査を選ぶ。
//!
//! ここは計算だけで、git・cargo・ファイルに触れるのは同じ crate の実行ファイル `sake-ci`。

pub mod change;
pub mod code;
pub mod flux;
pub mod guests;
pub mod jobs;
pub mod map;
pub mod pick;
pub mod proof;
pub mod repo;
pub mod suite;
pub mod symbol;
pub mod times;
