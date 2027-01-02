//! advapi32 の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリもレジストリの状態も名指せないので、試験はゲストを動かさずに済む。ゲストの引数を
//! 読み、答えを書き戻すのは `sake-advapi32` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod cng_guest;
pub mod ncrypt;
#[cfg(test)]
mod fixture;
pub mod access;
pub mod account;
pub mod acl;
pub mod aes_key;
pub mod bcrypt;
pub mod cases;
pub mod cred;
pub mod crypt;
pub mod descriptor;
pub mod entries;
pub mod etw;
pub mod eventlog;
pub mod handle;
pub mod inherit;
pub mod key;
pub mod lsa;
pub mod marshal;
pub mod opened;
pub mod pieces;
pub mod perf;
pub mod private_key;
pub mod prng;
pub mod privilege;
pub mod public_key;
pub mod profile;
pub mod random;
pub mod sddl;
pub mod service;
pub mod sid;
pub mod store;
#[cfg(test)]
mod testing;
pub mod token;
pub mod trace;
pub mod unicode;
