//! PROPVARIANT (ole32 の `PropVariantClear`)。
//!
//! Windows 実機 (guest/wasapidev.golden) で測った決まり: 文字列 (VT_LPWSTR) は CoTaskMemFree と同じく返し、16 バイトを全て 0 にして
//! S_OK。最後のエラーは変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::win::ole32::com::S_OK;

/// PROPVARIANT の関数。
pub static APIS: [Api; 1] = [api!(Ole32, "PropVariantClear", prop_variant_clear)];

/// VT_LPWSTR。
const VT_LPWSTR: u16 = 31;

/// # 契約
/// - 拒む: VT_LPWSTR でない型か、CoTaskMemAlloc のブロックでない文字列なら `End`。読み書きできなければ access violation
/// - 後: 文字列を返し、16 バイトを全て 0 にして S_OK。最後のエラーは変えない @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を返した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va,)) -> Result<Reply, End>)]
fn prop_variant_clear(ctx: &mut Ctx<'_, '_, Ole32>, (value,): (Va,)) -> Result<Reply, End> {
    const API: &str = "PropVariantClear";
    let [k0, k1, _, _, _, _, _, _, t0, t1, t2, t3, _, _, _, _] = match ctx.read_or_raise::<[u8; 16]>(value)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if u16::from_le_bytes([k0, k1]) != VT_LPWSTR {
        return Err(unsupported(API, Ole32Case::PropertyType));
    }
    super::malloc::free_task_block(ctx, API, u32::from_le_bytes([t0, t1, t2, t3]))?;
    Ok(ctx.write_or_raise(value, &[0; 16])?.err().unwrap_or(Reply::Return(S_OK)))
}
