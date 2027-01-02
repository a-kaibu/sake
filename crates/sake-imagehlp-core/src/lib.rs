//! imagehlp の計算と処理の関数。
//!
//! この crate は `sake` を引かないので、実行の文脈は名指せない。関数はゲストのメモリと開いたファイルを、借りた口からだけ触る。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod calls;
pub mod cases;
pub mod addresses;
pub mod cert;
pub mod checksum;
pub mod digest;
mod header;
pub mod image;
pub mod modinfo;
pub mod modules;
pub mod nt_header;
pub mod pdb;
mod opened;
pub mod search;
pub mod stackwalk;
pub mod symbols;
pub mod tree;
pub mod undname;
