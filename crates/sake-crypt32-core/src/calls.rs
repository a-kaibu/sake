//! `CryptBinaryToString` と `CryptStringToBinary`。ゲストのメモリは sake-winapi の口だけで読み書きする。

mod binary;
mod memory;
mod text;
#[cfg(test)]
mod tests;

pub use binary::{string_to_binary_a, string_to_binary_w};
pub use text::{binary_to_string_a, binary_to_string_w};

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

sake_core::cases! {
    /// 文字列の変換の、扱わない使い方。
    CryptStringCase {
        BytesOutsideCodePage = "コードページの文字にならないバイトを W の文字列にする CRYPT_STRING_BINARY",
        TextOutsideCodePage = "コードページに無い文字のある W の文字列",
    }
}

/// 関数の借りる状態。
pub struct Strings<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 既定のコードページ。
    pub code_page: CodePage,
}

/// 扱わない使い方。
fn case(case: CryptStringCase) -> Halt {
    Halt::Refused(case.into())
}

/// 文字列の形。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ansi,
    Wide,
}
