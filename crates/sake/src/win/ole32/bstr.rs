//! BSTR の置き方: 8 バイトの境のブロックに、中身のバイトの数の語、中身、終わりの 0 の順に置き、中身の番地を渡す
//! (guest/bstr.golden)。oleaut32 の `Sys*String*` と、BSTR を返す COM のオブジェクトが使う。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::memory::regions::At;
use sake_geom::Span;
use sake_num::{Absent, OrAbsent as _};

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::ctx::{Ctx, DllState};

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
const fn string_of(block: u32) -> u32 {
    block.wrapping_add(PREFIX)
}

/// ヒープのブロック `block` を、中身が `bytes` バイトの BSTR にする。
///
/// # 契約
/// - 前: `block` は `bytes` + 6 バイト以上の使っているブロックの先頭 @caller
/// - 拒む: 書けなければ `None`、kome の失敗なら `End`
/// - 後: 前の語に `bytes`、`contents` があれば中身、終わりの 0 を書き、BSTR の番地を返す @test(sake::guests bstr::the_default_host_matches_windows)
#[flux_rs::spec(fn<D>(&mut Ctx<D>, Span<u32>, Option<Vec<u8>>) -> Result<Option<u32>, End>)]
pub fn fill<D: DllState>(ctx: &mut Ctx<'_, '_, D>, Span { start: block, len: bytes }: Span<u32>, contents: Option<Vec<u8>>) -> Result<Option<u32>, End> {
    let string = string_of(block);
    let end = At { base: string, offset: bytes }.address();
    let parts = [(block, bytes.to_le_bytes().to_vec()), (string, contents.absent_default(Absent::Omitted)), (end, vec![0; 2])];
    for (at, part) in parts {
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &part).or_fault()?.is_err() {
            return Ok(None);
        }
    }
    Ok(Some(string))
}
