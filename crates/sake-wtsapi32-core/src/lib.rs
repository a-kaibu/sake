//! wtsapi32 (端末のセッション) の処理。
//!
//! この crate は `sake` を引かない。表の行と、状態を借りるビューと、頼み (ヒープ) を運ぶ殻は `sake-services` の wtsapi32 にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod ask;
pub mod server;
pub mod session;

sake_core::cases! {
    /// wtsapi32 の、扱わない使い方。
    Wtsapi32Case {
        OtherThreadsWindow = "他のスレッドのウィンドウ",
        RegisteredAfterMixedRemoval = "両方の種類を登録してから一つ外したウィンドウの登録",
        RegistrationsRunOut = "登録の数が 32 ビットを超える",
        UnknownServer = "開いていないサーバーのハンドル",
        UnreadableServerName = "読めないサーバーの名前",
        UnwritableOut = "書けない出力先",
        HeapExhausted = "答えを置くヒープが取れない",
        ForeignMemory = "wtsapi32 が渡したのでない番地の解放",
    }
}
