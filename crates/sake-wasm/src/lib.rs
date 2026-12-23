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
//! | [`translate`] | ブロックの切り出し |
//! | [`tier`] | 最適化の段: Guest SSA のブロックから、演算をその場で計算し途中の状態を出口でだけ作る Wasm |
//! | [`wide`] | 64 ビットの CPU のブロック (Guest SSA) から作る Wasm |
//! | [`compiler`] | 実行器なしで x86 の命令バイトから最適化したブロックを作る入口 |
//! | [`dispatch`] | 統括: 翻訳・実行・参照実行器への受け渡し。よく走るブロックを最適化の段へ上げる。参照実行器の `run` と同じ契約 |
//!
//! 生成したコードは、命令ごとに参照実行器と同じ契約を守る: 完了するか何も変えないかの
//! どちらかで、メモリへの書き込みは命令ごとに一度だけ、全ての読み出しの後に行う。
//!
//! x86 の命令の意味の定義は二つある。baseline の生成コードは演算を import で sake-cpu の同じ関数に
//! 任せるので、参照実行器と意味を共有する。最適化の段 ([`tier`]) は Guest SSA (sake-ssa) の演算を
//! Wasm でその場で計算する二つ目の定義で、参照実行器との一致を差分試験 (縦断シナリオと無作為な命令の列) と
//! 簡約の規則の z3 の証明 (lint rewrites-proved) で確かめる。三つ目の定義は作らない: 新しい段や実行器は
//! この二つのどちらかを使う。
//!
//! Wasm を動かすのはホストである ([`dispatch::Engine`])。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

pub mod abi;
pub mod adapter;
pub mod batch;
mod cache;
pub mod chain;
pub mod body;
pub mod compiler;
pub mod dispatch;
mod divide;
mod emit;
mod fast;
pub mod float;
mod flags;
mod lanes;
mod ops;
mod plan;
pub mod head;
pub mod region;
pub mod helpers;
pub mod links;
pub mod shelf;
pub mod tier;
pub mod translate;
mod ways;
pub mod wide;

pub use self::emit::{TargetProfile, Tiering};
