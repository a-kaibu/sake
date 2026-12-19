//! sake-cpu: x86-32 の命令の意味定義と参照実行器。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`inst`] | 命令の意味定義 (幅、レジスタ、フラグ、メモリ作用) |
//! | [`alu`] | 演算の値とフラグ。純粋な関数 |
//! | [`decode`] | バイト列から命令への解読 |
//! | [`exec`] | 明示的なメモリアクセスを通る参照実行器 |
//! | [`f80`] | x87 の 80 ビットの浮動小数点の演算 (丸め、精度、例外のフラグ) |
//! | [`fpu`] | x87 の状態 (レジスタのスタック、制御語、状態語) |
//!
//! OS の API、ホスト、kome のどれにも依存しない。対応範囲は i686 の整数命令と x87 の命令で、
//! 範囲の外の命令は [`exec::Exit::Unsupported`] として止まる (定義されていない命令の
//! 例外とは区別する)。
#![no_std]

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

pub mod alu;
pub mod context;
pub mod decode;
pub mod exec;
pub mod f80;
pub mod fpu;
pub mod ieee;
pub mod inst;
#[cfg(kani)]
mod proofs;
pub mod sse;
mod state;

pub use state::{Cpu, Flags, Part, Reg, RegRef, Width};
