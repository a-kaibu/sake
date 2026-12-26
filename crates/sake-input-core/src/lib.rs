//! 入力の DLL の計算: DirectInput のデータの形式と状態の並べ方 ([`dinput`])。
//! ゲストのメモリもスレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod dinput;
pub mod key;
