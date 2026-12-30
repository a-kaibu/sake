//! BSTR の置き方: 8 バイトの境のブロックに、中身のバイトの数の語、中身、終わりの 0 の順に置き、中身の番地を渡す
//! (guest/bstr.golden)。oleaut32 の `Sys*String*` と、BSTR を返す COM のオブジェクトが使う。

use sake_geom::Span;

use crate::guest::{Guest, Va};
use crate::step::Halt;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 前の、バイトの数の語の大きさ。
const PREFIX: u32 = 4;
/// 長さの前の語と終わりの 0 を足した大きさ。
pub const EXTRA: u32 = 6;
/// 断られない最も長いバイトの長さ (guest/bstrmore.golden の null.ffffffea)。
const MOST_BYTES: u32 = 0xFFFF_FFEA;

/// 中身が `bytes` バイトの BSTR の置き場所の大きさ。
///
/// # 契約
/// - 拒む: [`MOST_BYTES`] を超えれば `None`
/// - 後: 中身に、前の語と終わりの 0 を足した大きさ (32 ビットであふれない) @kani(oleaut_bstr_byte_room) @test(sake::guests bstrmore::the_default_host_matches_windows)
#[must_use]
pub const fn byte_room(bytes: u32) -> Option<u32> {
    if bytes <= MOST_BYTES { bytes.checked_add(EXTRA) } else { None }
}

/// BSTR `string` のヒープのブロックの先頭。
///
/// # 契約
/// - 拒む: NULL なら `None`
/// - 後: 前の語の番地 ([`string_of`] の逆) @test(sake::guests bstr::the_default_host_matches_windows) @kani(oleaut_bstr_block)
#[must_use]
pub const fn block_of(string: u32) -> Option<u32> {
    if string == 0 { None } else { Some(string.wrapping_sub(PREFIX)) }
}

/// ヒープのブロック `block` に置いた BSTR の番地。
///
/// # 契約
/// - 後: 前の語の後の番地 @test(sake::guests bstr::the_default_host_matches_windows) @kani(oleaut_bstr_block)
#[must_use]
pub const fn string_of(block: u32) -> u32 {
    block.wrapping_add(PREFIX)
}

/// ヒープのブロック `block` を、中身が `bytes` バイトの BSTR にする (`Span` は先頭と中身の長さ): 前の語に `bytes`、`contents` があれば中身、終わりの 0 を
/// 書き、BSTR の番地を返す。`block` は `bytes` + [`EXTRA`] バイト以上の使っているブロックの先頭。
///
/// # Errors
///
/// 書けなければ [`Halt::Fault`]。
pub fn write(guest: &mut Guest<'_>, Span { start: block, len: bytes }: Span<u32>, contents: Option<&[u8]>) -> Result<u32, Halt> {
    let string = string_of(block);
    guest.write(Va::new(block), &bytes.to_le_bytes())?;
    if let Some(contents) = contents {
        guest.write(Va::new(string), contents)?;
    }
    guest.write(Va::new(string.wrapping_add(bytes)), &[0; 2])?;
    Ok(string)
}
