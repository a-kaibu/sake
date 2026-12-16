//! sake-wasm: baseline コンパイラ。sake-cpu の命令の意味定義から、基本ブロックを
//! WebAssembly の module へ翻訳する。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`adapter`] | 受け口の module (ブロックの import を、結果を一つ返すホストの export に繋ぐ) |
//! | [`chain`] | つなぎの module (つなぎの表を持ち、Next で抜けたブロックを次のブロックへ末尾呼び出しで移す) |
//! | [`head`] | ブロックの module の頭 (型・import・export、翻訳器が一度だけ作る) |
//! | [`body`] | 書き出し途中の関数の本体 (命令を足すたびに符号にする) |
//! | [`abi`] | 生成した module とホストの約束 (状態の記憶、import、返る理由) |
//! | [`helpers`] | 演算の import のホスト側 (sake-cpu の alu を呼ぶ) |
//! | [`region`] | ゲストのメモリの内容を置く一続きの領域 (実行器が置き場所を決める) |
//! | [`translate`] | ブロックの切り出し |
//! | [`tier`] | 最適化の段: Guest SSA のブロックから、演算をその場で計算し途中の状態を出口でだけ作る Wasm |
//! | [`compiler`] | 実行器なしで x86 の命令バイトから最適化したブロックを作る入口 |
//! | [`dispatch`] | 統括: 翻訳・実行・参照実行器への受け渡し。よく走るブロックを最適化の段へ上げる。参照実行器の `run` と同じ契約 |
//!
//! 生成したコードは、命令ごとに参照実行器と同じ契約を守る: 完了するか何も変えないかの
//! どちらかで、メモリへの書き込みは命令ごとに一度だけ、全ての読み出しの後に行う。演算は
//! import を通して sake-cpu の同じ関数を呼ぶので、意味は一つしかない。
//!
//! Wasm を動かすのはホストである ([`dispatch::Engine`])。

pub mod abi;
pub mod adapter;
pub mod chain;
pub mod body;
pub mod compiler;
pub mod dispatch;
mod divide;
mod emit;
mod fast;
mod flags;
mod ops;
pub mod head;
pub mod helpers;
pub mod region;
pub mod tier;
pub mod translate;

pub use emit::{TargetProfile, Tiering};
