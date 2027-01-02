//! 通信の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリは名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに済む。
//! ゲストの引数を読み、答えを書き戻すのは `sake-services` の ws2_32 と dnsapi である。
//! [`local`] は OS の番号を持たないソケットの状態で、ファイルの意味 (`sake-files`) が記述子につなぐ。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod address;
pub mod cases;
pub mod dns;
pub mod inet;
pub mod local;
pub mod names;
pub mod netdb;
pub mod socket;
pub mod sockets;
pub mod startup;
pub mod winsock;
