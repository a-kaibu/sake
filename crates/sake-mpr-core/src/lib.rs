//! mpr (網の名前) の処理。
//!
//! この crate は `sake` を引かない。表の行は `sake-services` の mpr にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod universal;

sake_core::cases! {
    /// mpr の、扱わない使い方。
    MprCase {
        UnreadablePath = "読めない道筋",
    }
}
