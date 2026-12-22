//! sake-arm64: Arm64 (AArch64) の命令の意味定義と参照実行器。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`state`] | レジスタ・フラグ・スレッドの基底 |
//! | [`alu`] | 整数の演算の値とフラグ。純粋な関数 |
//! | [`inst`] | 命令の意味の型 |
//! | [`decode`] | 32 ビットの語から命令への解読 |
//!
//! 利用者のコード (EL0) だけを扱う。OS の API、ホスト、kome のどれにも依存しない。SVC は番号つきの
//! 出口で、その意味は OS の側が決める。
//!
//! 解読は、この CPU に無い命令 ([`decode::Refusal::Undefined`]、実機と同じ未定義の例外) と、CPU には
//! あるがこの crate が扱わない命令 ([`decode::Refusal::Unsupported`]) を区別する。
//!
//! 命令の表は Arm の機械可読の仕様 (AARCHMRS、BSD 3-Clause) と、命令の意味は Arm の公式の擬似コードから
//! 作られた Sail のモデル (rems-project/sail-arm、BSD 3-Clause Clear) と、試験で突き合わせる。
//! どちらのコードも製品には入れない。
#![no_std]

// Flux の標準ライブラリの篩型。全ての製品の crate が読む (docs/flux.md)。
#[cfg(flux)]
extern crate flux_core;

pub mod alu;
pub mod bits;
pub mod decode;
pub mod inst;
#[cfg(kani)]
mod proofs;
pub mod state;

pub use self::state::{Cpu, Gpr, Index, Nzcv, Size};
