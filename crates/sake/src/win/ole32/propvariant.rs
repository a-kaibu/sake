//! PROPVARIANT (ole32 の `PropVariantClear`)。
//!
//! Windows 実機 (guest/propclear.golden) で測った決まり: 型の持つ CoTaskMemAlloc のブロックを返し、16 バイト (予約の語と値の全て) を
//! 0 にして S_OK。NULL の PROPVARIANT は何もせずに S_OK。最後のエラーは変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::win::ole32::com::S_OK;

#[cfg(kani)]
mod proofs;

/// PROPVARIANT の関数。
pub static APIS: [Api; 1] = [api!(Ole32, "PropVariantClear", prop_variant_clear)];

/// 型 `kind` の、値の二語が `low`・`high` の PROPVARIANT が持つ CoTaskMemAlloc のブロックの番地。
///
/// # 契約
/// - 拒む: 測っていない型なら `None`
/// - 後: VT_EMPTY・VT_NULL・VT_I2・VT_I4・VT_R8・VT_DATE・VT_ERROR・VT_BOOL・VT_UI4・VT_I8・VT_UI8・VT_FILETIME は持たないので 0、VT_LPSTR・VT_LPWSTR・VT_CLSID は初めの語、VT_BLOB は二番目の語 @kani(prop_variant_owned) @test(sake::guests propclear::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型と語はどの値でも (選ぶだけ)
#[flux_rs::spec(fn(u16, u32, u32) -> Option<u32>)]
const fn owned(kind: u16, low: u32, high: u32) -> Option<u32> {
    match kind {
        0..=3 | 5 | 7 | 10 | 11 | 19..=21 | 64 => Some(0),
        30 | 31 | 72 => Some(low),
        65 => Some(high),
        _ => None,
    }
}

/// # 契約
/// - 拒む: [`owned`] の拒む型か、CoTaskMemAlloc のブロックでない番地なら `End`。読み書きできなければ access violation
/// - 後: [`owned`] のブロックを返し、16 バイトを全て 0 にして S_OK。NULL の PROPVARIANT は何もせずに S_OK。最後のエラーは変えない @test(sake::guests propclear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを返した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va,)) -> Result<Reply, End>)]
fn prop_variant_clear(ctx: &mut Ctx<'_, '_, Ole32>, (value,): (Va,)) -> Result<Reply, End> {
    const API: &str = "PropVariantClear";
    if value.get() == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let [k0, k1, _, _, _, _, _, _, a0, a1, a2, a3, b0, b1, b2, b3] = match ctx.read_or_raise::<[u8; 16]>(value)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let block = owned(u16::from_le_bytes([k0, k1]), u32::from_le_bytes([a0, a1, a2, a3]), u32::from_le_bytes([b0, b1, b2, b3]))
        .ok_or_else(|| unsupported(API, Ole32Case::PropertyType))?;
    super::malloc::free_task_block(ctx, API, block)?;
    Ok(ctx.write_or_raise(value, &[0; 16])?.err().unwrap_or(Reply::Return(S_OK)))
}
