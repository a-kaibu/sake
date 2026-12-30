//! XInput の三つの版 (xinput1_3・xinput1_4・xinput9_1_0) の関数の処理。
//!
//! この crate は `sake` を引かない。表の行と、状態を借りるビューは `sake-input` にある。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod pads;
