//! imm32 (IME の入力文脈) の処理。
//!
//! この crate は `sake` を引かない。表の行と、状態を借りるビューと、頼みを運ぶ殻は `sake-input` の imm32 にある。

#![forbid(unsafe_code)]

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod context;
pub mod status;
pub mod window;

sake_core::cases! {
    /// imm32 の、扱わない使い方。
    Imm32Case {
        MissingWindow = "無いウィンドウ",
        NullStatusOut = "方式を書く番地が NULL の ImmGetConversionStatus",
        OtherThreadsWindow = "他のスレッドのウィンドウ",
        WesternCompositionFont = "1252 の Windows の ImmSetCompositionFontA",
        UnknownContext = "既定の入力文脈の他の入力文脈 (ImmCreateContext は扱わない)",
        UnmeasuredNullWindow = "NULL のウィンドウに入力文脈を付ける",
        ContextsRunOut = "入力文脈の番号が尽きた",
    }
}
