//! XAudio2 の純粋な計算。ゲストのメモリも、スレッドも、ホストも持たない (`sake` に依らないので、文脈の型を書けない)。
//!
//! 一回の拍で一つの声が何標本を使い、どの順に何を知らせるかは [`queue`] と [`pace`] が決める。使う標本は範囲
//! ([`queue::Event::Take`]) で返し、ゲストのメモリから読むのは呼ぶ側。受ける形式と周波数は [`format`] と [`quantum`]、声から受け手への
//! 初めの音量は [`levels`]。どの答えも Windows の xaudio2_9.dll の出力 (guest/xaudio*.golden) から求めた規則で、値の型 ([`units`]) は
//! Windows の受ける範囲の外の値を持てない。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

mod blend;
pub mod adpcm;
pub mod args;
pub mod building;
pub mod control;
pub mod effects;
pub mod engine;
pub mod filter;
pub mod format;
pub mod levels;
pub mod lifecycle;
pub mod making;
pub mod meter;
pub mod mix;
pub mod pace;
pub mod pass;
pub mod piece;
#[cfg(kani)]
mod proofs;
pub mod quantum;
pub mod queries;
pub mod queue;
pub mod rack;
pub mod resample;
pub mod state;
pub mod units;
pub mod voice;
pub mod xapo;
pub mod volume_meter;
