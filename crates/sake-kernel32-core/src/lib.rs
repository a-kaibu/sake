//! kernel32 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake` の kernel32 である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub use sake_winapi::{error, word};

pub mod appcore;
pub mod atoms;
pub mod badptr;
pub mod console;
pub mod counts;
pub mod ctype;
pub mod datafile;
pub mod locale;
pub mod machine;
pub mod boundary;
pub mod callbacks;
pub mod cases;
pub mod clock;
pub mod compare;
pub mod codepage;
pub mod critical;
pub mod dates;
pub mod exception;
pub mod environ;
pub mod dep;
pub mod files;
pub mod geo;
pub mod package;
pub mod power;
pub mod region;
pub mod handles;
pub mod interlocked;
pub mod language;
pub mod library_search;
pub mod launch;
pub mod ledger;
pub mod resources;
pub mod runtime;
pub mod sessions;
pub mod sortkey;
pub mod mapping;
pub mod memory;
pub mod message;
pub mod modules;
pub mod movefile;
pub mod muldiv;
pub mod notice;
pub mod pipe;
pub mod ports;
pub mod pointer;
pub mod processor;
pub mod process;
pub mod status;
pub mod strings;
pub mod sync;
#[cfg(test)]
mod testing;
pub mod thread;
pub mod ticks;
pub mod version;
pub mod wait;
pub mod zone;
