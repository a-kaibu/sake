//! crypt32 の文字列の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリも実行の文脈も名指せず、バイトと字の列から答えを作るだけである。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod authenticode;
pub mod base64;
pub mod calls;
pub mod cert;
pub mod decode;
pub mod der;
pub mod encode;
#[cfg(test)]
mod fixture;
pub mod hex;
mod layout;
pub mod name;
pub mod msg;
pub mod query;
pub mod roots;
pub mod server;
pub mod signed;
pub mod store;
pub mod trust;

/// CRYPT_STRING_BASE64。
pub const BASE64: u32 = 1;
/// CRYPT_STRING_BINARY。
pub const BINARY: u32 = 2;
/// CRYPT_STRING_BASE64URI。
pub const BASE64_URI: u32 = 0xD;
/// CRYPT_STRING_HASHDATA。
pub const HASH_DATA: u32 = 0x1000_0000;
/// CRYPT_STRING_STRICT。
pub const STRICT: u32 = 0x2000_0000;
/// CRYPT_STRING_PERCENTESCAPE。
pub const PERCENT_ESCAPE: u32 = 0x0800_0000;
/// CRYPT_STRING_NOCRLF。
pub const NO_CRLF: u32 = 0x4000_0000;
/// CRYPT_STRING_NOCR。
pub const NO_CR: u32 = 0x8000_0000;
