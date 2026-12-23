//! 文字列と写し合う、バイトの一次元の配列。

use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;

use super::layout::{Bound, size};
use super::{Array, E_INVALIDARG, E_OUTOFMEMORY, Stop, bounds_at, bytes_at, failed, make, put};

/// バイトの配列 `array` の中身。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え。NULL (Windows が落ちる) と、一次元でない配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 全ての要素 @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Vec<u8>, Stop>)]
pub(in crate::win::oleaut32) fn contents(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: u32) -> Result<Vec<u8>, Stop> {
    if array == 0 {
        return Err(unsupported(api, Oleaut32Case::ByteArrayShape).into());
    }
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if array.dims != 1 {
        return Err(unsupported(api, Oleaut32Case::ByteArrayShape).into());
    }
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    let count = size(array.element, &bounds).ok_or(failed(E_OUTOFMEMORY))?;
    bytes_at(ctx, Va::new(array.data), count)
}

/// 中身が `contents` の、下限が 0 の新しいバイトの配列。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え、kome の失敗なら `End`
/// - 後: SafeArrayCreate と同じ配列の番地 @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取った後で書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, &[u8]) -> Result<u32, Stop>)]
pub(in crate::win::oleaut32) fn make(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, contents: &[u8]) -> Result<u32, Stop> {
    let count = u32::try_from(contents.len()).map_err(|_| failed(E_OUTOFMEMORY))?;
    let made = match make::apart(ctx, api, BYTE, &[Bound { count, low: 0 }]) {
        Ok(0) | Err(Stop::Answer(_)) => return Err(failed(E_OUTOFMEMORY)),
        made => made?,
    };
    let array = Array::read(ctx, made, E_OUTOFMEMORY)?;
    put(ctx, Va::new(array.data), contents)?;
    Ok(made)
}

/// VT_UI1。
const BYTE: u16 = 0x11;
