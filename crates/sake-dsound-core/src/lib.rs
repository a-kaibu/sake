//! DirectSound (dsound.dll) の計算: フレームの境 ([`frame`])、錠の範囲と旗 ([`lock`])、音量とパン ([`gain`])、再生位置と通知の
//! 距離 ([`cursor`])、時と量 ([`clock`])。ゲストのメモリもスレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod access;
pub mod buffer;
pub mod bytes;
pub mod caps;
pub mod cases;
pub mod clock;
pub mod com;
pub mod creation;
pub mod cursor;
pub mod device;
pub mod endpoint;
pub mod frame;
pub mod gain;
pub mod lock;
pub mod notify;
pub mod object;
pub mod play;
pub mod result;
pub mod state;
pub mod wave;

#[cfg(kani)]
mod proofs;
