//! wininet の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリは `sake-winapi` の口だけで読み書きするので、試験はゲストを動かさずに済む。
//! 表の行と、状態を借りるビューは `sake-services` の wininet にある。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod auth;
pub mod canon;
pub mod proxy;
pub mod cookie;
pub mod crack;
pub mod http;
pub mod time;

sake_core::cases! {
    /// wininet の、扱わない使い方。
    WininetCase {
        HeapExhausted = "InternetCrackUrl の入れ物を取れないヒープ",
        HandlesRunOut = "wininet のハンドルの番号を使い切る",
        LongText = "65536 単位より長い文字列",
        UnreadableText = "読めない文字列",
        UnwritableOut = "書けない出力先",
        NonAsciiText = "ASCII でない名前を UTF-16 で答える",
        UnmeasuredAdd = "測っていないヘッダーの追加の仕方",
        UnmeasuredQuery = "測っていないヘッダーの問い合わせ",
        UnmeasuredOption = "測っていないオプション",
        UnmeasuredUrl = "測っていない形の URL",
        UnmeasuredOpen = "測っていないハンドルの開き方",
        UnmeasuredSend = "測っていない形の HTTP の送受信",
        FileTransferUrl = "InternetOpenUrl の ftp: と file:",
        UnmeasuredResponse = "測っていない形の HTTP の返事",
        Redirects = "たどる先のある返事",
        Authentication = "認証を求める返事",
        BusyHandle = "非同期の操作を待っているハンドルの別の操作",
        HighCallback = "4 GiB より上の状態の知らせの手続き",
    }
}
