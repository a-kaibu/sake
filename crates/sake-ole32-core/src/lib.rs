//! ole32 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリは名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに済む。
//! ゲストの引数を読み、ゲストのオブジェクトの関数を呼び、答えを書き戻すのは `sake-ole32` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod activate;
pub mod cases;
pub mod classes;
pub mod classobj;
pub mod coinit;
pub mod dragdrop;
pub mod errinfo;
pub mod flow;
pub mod guid;
pub mod hstream;
pub mod malloc;
mod out;
pub mod marshal;
pub mod place;
pub mod propvariant;
pub mod refs;
pub mod registry;
pub mod request;
pub mod security;
pub mod sequential;
pub mod serial;
pub mod shared;
pub mod taskbar;
pub mod stat;
pub mod wmi;
