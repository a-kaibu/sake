//! DirectShow (quartz.dll と sake の MPEG の絵と音の流れ) の計算: MPEG-1 のシステムストリームを分けて復号し、絵の時刻と PCM を出す
//! ([`stream`])。ゲストのメモリもスレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod stream;
