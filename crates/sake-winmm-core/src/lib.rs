//! winmm の MCI の計算: 文字列の命令の読み方 ([`words`])、時の単位と位置 ([`unit`])、失敗の番号 ([`code`])。
//! ゲストのメモリもスレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod answer;
pub mod chime;
pub mod code;
pub mod command;
pub mod devices;
pub mod effect;
pub mod errortext;
pub mod joystick;
pub mod mciparams;
pub mod midi;
pub mod mixer;
pub mod flags;
pub mod layout;
pub mod mci;
pub mod route;
pub mod send;
pub mod table;
pub mod mmio;
pub mod movie;
pub mod record;
pub mod riff;
pub mod timecaps;
pub mod timer;
pub mod unit;
pub mod volume;
pub mod wasapi;
pub mod wave;
pub mod waveinfo;
pub mod words;

#[cfg(test)]
mod testing;
