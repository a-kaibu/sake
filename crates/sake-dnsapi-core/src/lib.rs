//! dnsapi (DNS の名前とレコード) の処理。ゲストのメモリは sake-winapi の口だけで読み書きする。
//!
//! 読み方と比べ方と写し方は `sake-net-core` の dns と names。ここはゲストのレコードと名前を読み、ヒープの頼みを出して書く。

pub mod compare;
pub mod copy;
pub mod names;
pub mod records;
mod memory;
#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

sake_core::cases! {
    /// dnsapi の、扱わない使い方。
    DnsapiCase {
        LongName = "65536 字以上の名前",
        NonAsciiName = "同じでない、ASCII でない字を持つ名前の比べ方 (Windows は並べ方の重みで比べる)",
        UnknownFormat = "0 から 6 の他の DNS_NAME_FORMAT",
        UnreadableMessage = "NULL の番地と読めない電文",
        UnconvertibleText = "ANSI のコードページで直せない電文の文字列",
        HeapExhausted = "尽きたプロセスのヒープ",
        UnwritableReceiver = "書けないレコードと出力先",
        UnknownFreeType = "DnsFreeFlat と DnsFreeRecordList の他の返し方",
        UnknownBlock = "読めないレコードと、レコードのブロックでない番地を返すこと",
        LongList = "1024 個を超えるレコードの並び",
        TooManyStrings = "4096 個を超える TXT の文字列",
    }
}

/// 関数の借りる状態。
pub struct Dns<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ANSI のコードページ。
    pub code_page: CodePage,
}

/// 扱わない使い方。
fn case(case: DnsapiCase) -> Halt {
    Halt::Refused(case.into())
}
