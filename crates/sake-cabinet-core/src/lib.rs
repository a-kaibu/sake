//! cabinet の計算と処理。
//!
//! この crate は `sake` を引かない。[`fdi`] の関数はゲストのメモリを sake-winapi の口だけで触り、ゲストの関数の呼び出しは頼みとして返すので、
//! 試験はゲストを動かさずに済む。表の行と状態を借りる所は `sake_services::cabinet` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod block;
pub mod copy;
pub mod fdi;
pub mod header;
pub mod lzx;
