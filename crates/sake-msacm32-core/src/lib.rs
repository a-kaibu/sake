//! msacm32.dll の中の駆動部の計算: PCM どうしの変換 ([`pcm`]) と、IMA と Microsoft の ADPCM の復号と圧縮 ([`adpcm`])。ゲストのメモリも
//! スレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。決まりは全て Windows の msacm32.dll の出力 (guest/acm*.golden)
//! から求めた。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod adpcm;
pub mod pcm;
