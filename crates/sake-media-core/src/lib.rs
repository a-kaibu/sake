//! 音と動画の補助の DLL の計算: X3DAudio の話者の配置と、構造体と、DLL の作りごとの計算 ([`x3daudio`])。
//! ゲストのメモリもスレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod avrt;
pub mod drawdib;
pub mod x3daudio;
pub mod msdmo;
