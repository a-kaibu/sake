//! 文字列の表し方: 定数の文字列の中身と、UTF-8 との間。

use super::case;

/// 定数の文字列の旗の、1 単位のバイト数。知らない旗は `None`。
///
/// # 契約
/// - 後: clang の作る 8 ビット (0x7C8) は 1、UTF-16 (0x7D0) は 2 @test(sake-mac-core foundation::string::tests::constants_are_read)
///
/// 篩型で絞らない: どの旗でも
#[must_use]
pub const fn width(flags: u64) -> Option<usize> {
    match flags {
        0x7C8 => Some(1),
        0x7D0 => Some(2),
        _ => None,
    }
}

/// 旗 `flags` の定数の文字列の中身 `bytes` の UTF-16。
///
/// # 契約
/// - 後: 8 ビットはバイトごと、UTF-16 は 2 バイトごと (下が先) @test(sake-mac-core foundation::string::tests::constants_are_read)
///
/// 篩型で絞らない: どの旗と中身でも (知らない旗は None)
#[must_use]
pub fn constant(flags: u64, bytes: &[u8]) -> Option<Vec<u16>> {
    match width(flags)? {
        1 => Some(bytes.iter().map(|byte| u16::from(*byte)).collect()),
        _ => Some(bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()),
    }
}

/// UTF-8 の `bytes` の UTF-16。UTF-8 でなければ `None` (`stringWithUTF8String:` は nil)。
///
/// # 契約
/// - 後: [`utf8`] の逆 @test(sake-mac-core foundation::string::tests::utf8_goes_and_comes_back)
///
/// 篩型で絞らない: どのバイトの並びでも
#[must_use]
pub fn from_utf8(bytes: &[u8]) -> Option<Vec<u16>> {
    match core::str::from_utf8(bytes) {
        Ok(text) => Some(text.encode_utf16().collect()),
        Err(_) => None,
    }
}

/// `units` の UTF-8。対にならないサロゲートがあれば `None` (`UTF8String` は NULL)。
///
/// # 契約
/// - 後: 対になった並びだけを移す @test(sake-mac-core foundation::string::tests::utf8_goes_and_comes_back)
///
/// 篩型で絞らない: どの並びでも
#[must_use]
pub fn utf8(units: &[u16]) -> Option<Vec<u8>> {
    // (対にならないサロゲートはそのままのコードポイントになり、`char` にならない)
    let text: Option<String> = case::points(units).into_iter().map(char::from_u32).collect();
    text.map(String::into_bytes)
}

#[cfg(test)]
mod tests;
