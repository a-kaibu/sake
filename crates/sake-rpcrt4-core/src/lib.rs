//! rpcrt4 (RPC) の、UUID と文字列の処理。
//!
//! この crate は `sake` を引かない。表の行と、頼み (ヒープ、GUID の列、最後のエラー) を運ぶ殻は `sake-services` の rpcrt4 にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod uuid;

sake_core::cases! {
    /// rpcrt4 の、扱わない使い方。
    Rpcrt4Case {
        HeapExhausted = "文字列のブロックが取れないとき",
        NullUuid = "NULL の UUID の文字列",
        TextNotAllocated = "rpcrt4 の割り当てたブロックでない文字列を放す",
    }
}
