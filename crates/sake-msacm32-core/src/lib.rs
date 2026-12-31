//! msacm32.dll の中の駆動部の計算: PCM どうしの変換 ([`pcm`]) 、IMA と Microsoft の ADPCM の復号と圧縮 ([`adpcm`])、形式と流れの変換 ([`format`])。ゲストのメモリも
//! スレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。決まりは全て Windows の msacm32.dll の出力 (guest/acm*.golden)
//! から求めた。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod adpcm;
pub mod answers;
pub mod adding;
pub mod beginning;
pub mod builtin;
pub mod calls;
pub mod cases;
pub mod describe;
pub mod describing;
pub mod driven;
pub mod drivers;
pub mod format;
pub mod host;
pub mod listing;
pub mod metrics;
pub mod opening;
pub mod pcm;
mod reading;
pub mod record;
pub mod script;
pub mod state;
pub mod streams;
pub mod suggest;
pub mod visit;
