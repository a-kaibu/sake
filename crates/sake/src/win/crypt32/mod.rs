//! crypt32 (証明書と暗号の文字列) の関数。

mod base64;
pub mod cases;
pub(super) mod decode;
pub(super) mod encode;
mod hex;
mod needs;

/// crypt32 の状態 (プロセスの [`crate::win::Windows`] の一部)。文字列の変換は何も覚えない。
#[derive(Debug, Default)]
pub struct Crypt32;

impl crate::win::ctx::DllState for Crypt32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.crypt32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.crypt32
    }
}

/// 文字列の文字種 (A 版か W 版か)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ansi,
    Wide,
}

/// CRYPT_STRING_STRICT。
const STRICT: u32 = 0x2000_0000;
/// CRYPT_STRING_PERCENTESCAPE。
const PERCENT_ESCAPE: u32 = 0x0800_0000;

/// この DLL の関数の表 ([`crate::win::api::Dll::Crypt32`] の [`crate::win::api::Dll::tables`])。win/crypt32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &decode::APIS,
    &encode::APIS,
];

impl crate::win::ctx::SetsLastError for Crypt32 {}
