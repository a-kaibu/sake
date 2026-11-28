//! sake-wasm: baseline コンパイラ。sake-cpu の命令の意味定義から、基本ブロックを
//! WebAssembly の module へ翻訳する。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`adapter`] | 受け口の module (ブロックの import を、結果を一つ返すホストの export に繋ぐ) |
//! | [`abi`] | 生成した module とホストの約束 (状態の記憶、import、返る理由) |
//! | [`helpers`] | 演算の import のホスト側 (sake-cpu の alu を呼ぶ) |
//! | [`translate`] | ブロックの切り出し |
//! | [`dispatch`] | 統括: 翻訳・実行・参照実行器への受け渡し。参照実行器の `run` と同じ契約 |
//!
//! 生成したコードは、命令ごとに参照実行器と同じ契約を守る: 完了するか何も変えないかの
//! どちらかで、メモリへの書き込みは命令ごとに一度だけ、全ての読み出しの後に行う。演算は
//! import を通して sake-cpu の同じ関数を呼ぶので、意味は一つしかない。
//!
//! Wasm を動かすのはホストである ([`dispatch::Engine`])。

pub mod abi;
pub mod adapter;
pub mod dispatch;
mod emit;
pub mod helpers;
pub mod translate;

pub use emit::TargetProfile;
