//! SAFEARRAY の最後の次元の作り直し (`SafeArrayRedim`)。
//!
//! 錠のかかった配列と FADF_FIXEDSIZE の配列は DISP_E_ARRAYISLOCKED。他は、データを新しい大きさの新しいブロックへ写し、増えた所は 0。記述と
//! 同じブロックのデータは、増えなければ動かさず、増えれば別のブロックへ出て FADF_CREATEVECTOR を失う。データの無い配列は、元が 0 バイト
//! のときだけ作り直せる。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::oleaut32::Oleaut32;

use super::layout::{self, Bound, CREATE_VECTOR, FIXED_SIZE, Redim, size};
use super::{Array, DISP_E_ARRAYISLOCKED, E_INVALIDARG, E_OUTOFMEMORY, S_OK, Stop, block, bounds_at, bytes_at, failed, free, put, settled};

/// 作り直す関数。
pub static APIS: [Api; 1] = [
    api!(Oleaut32, "SafeArrayRedim", safe_array_redim),
];

const API: &str = "SafeArrayRedim";

/// 番地 `array` の配列の最後の次元を、番地 `bound` の範囲にする。
///
/// # 契約
/// - 拒む: NULL と、要素の在るはずのデータの無い配列は E_INVALIDARG、作り直せない配列は DISP_E_ARRAYISLOCKED、大きすぎれば E_OUTOFMEMORY の答え。落ちる要素が放すものを持てば `Unsupported`、kome の失敗なら `End`
/// - 後: S_OK で最後のエラーは 0。規則はこのファイルの先頭 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32) -> Result<u32, Stop>)]
fn change(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32, bound: u32) -> Result<u32, Stop> {
    if bound == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if array.locks != 0 || array.has(FIXED_SIZE) {
        return Err(failed(DISP_E_ARRAYISLOCKED));
    }
    let wanted = bounds_at(ctx, Va::new(bound), 1)?;
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let after: Vec<Bound> = wanted.iter().chain(bounds.iter().skip(1)).copied().collect();
    let (Some(old), Some(new)) = (size(array.element, &bounds), size(array.element, &after)) else {
        return Err(failed(E_OUTOFMEMORY));
    };
    match layout::redim(array.has(CREATE_VECTOR), array.data != 0, old, new) {
        Redim::Missing => return Err(failed(E_INVALIDARG)),
        Redim::Keep => array.check_empty(ctx, API, new, old)?,
        Redim::Move => moved(ctx, array, old, new)?,
    }
    let bytes: Vec<u8> = wanted.iter().flat_map(|bound| bound.to_bytes()).collect();
    put(ctx, array.bounds(), &bytes)?;
    Ok(S_OK)
}

/// 配列 `array` の `old` バイトのデータを、`new` バイトの新しいブロックへ移す。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答えで、最後のエラーは、記述と同じブロックのデータなら ERROR_NOT_ENOUGH_MEMORY、他は 0。落ちる要素が放すものを持てば `Unsupported`、kome の失敗なら `End`
/// - 後: 初めの `new` バイトまでを写し、増えた所は 0。元のブロックは放した @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックへ写す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープが断る)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Array, u32, u32) -> Result<(), Stop>)]
fn moved(ctx: &mut Ctx<'_, '_, Oleaut32>, array: Array, old: u32, new: u32) -> Result<(), Stop> {
    let vector = array.has(CREATE_VECTOR);
    if array.data != 0 {
        array.check_empty(ctx, API, new, old)?;
    }
    let Some(data) = block(ctx, new)? else {
        if !vector {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        return Err(failed(E_OUTOFMEMORY));
    };
    if array.data != 0 {
        let kept = bytes_at(ctx, Va::new(array.data), old.min(new))?;
        put(ctx, Va::new(data), &kept)?;
        if vector {
            array.set_features(ctx, array.features & !CREATE_VECTOR)?;
        } else {
            free(ctx, API, array.data)?;
        }
    }
    array.set_data(ctx, data)
}

/// `SafeArrayRedim(配列, 新しい範囲)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`change`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn safe_array_redim(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, bound): (u32, u32)) -> Result<Reply, End> {
    settled(change(ctx, array, bound))
}
