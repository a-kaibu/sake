//! DirectShow (quartz.dll と sake の MPEG の絵と音の流れ) の計算: MPEG-1 のシステムストリームを分けて復号し、絵の時刻と PCM を出す
//! ([`stream`])。MIDI の長さ ([`score`])、絵の画素の並び ([`rows`])、再生の時刻 ([`time`])。ゲストのメモリもスレッドもホストも持たない (`sake` に依らないので、文脈の型を書けない)。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod cases;
pub mod com;
pub mod controls;
pub mod events;
pub mod graph;
pub mod loading;
pub mod making;
pub mod movie;
pub mod notices;
pub mod playback;
pub mod rows;
pub mod score;
pub mod songs;
pub mod stream;
pub mod time;
pub mod transport;
pub mod waiting;
