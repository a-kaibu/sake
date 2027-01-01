//! sake-x64: x86-64 (64 ビットモード) の命令の意味定義と参照実行器。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`inst`] | 命令の意味定義 (幅、レジスタ、フラグ、メモリ作用) |
//! | [`alu`] | 演算の値とフラグ。64 ビットの式だけを持ち、32 ビットまでは sake-cpu の式を使う |
//! | [`context`] | FXSAVE の像 |
//! | [`decode`] | バイト列から命令への解読 |
//! | [`exec`] | 明示的なメモリアクセスを通る参照実行器 |
//!
//! OS の API、ホスト、kome のどれにも依存しない。対応範囲は整数・x87・MMX・SSE・SSE2 の命令で、範囲の外の命令は
//! [`exec::Exit::Unsupported`] として止まる (定義されていない命令の例外とは区別する)。
#![no_std]

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

extern crate alloc;

pub mod alu;
pub mod context;
pub mod decode;
mod decoded;
pub mod exec;
pub mod inst;
#[cfg(kani)]
mod proofs;
mod state;

pub use self::state::{Bank, ByteHigh, Cpu, High, Reg, RegRef, Width, XmmReg, canonical, DescriptorRequest, SegmentLoad, Stored, SystemStore};
