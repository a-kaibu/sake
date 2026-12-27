//! SAFEARRAY の最後の次元の作り直し (`SafeArrayRedim`)。
//!
//! 錠のかかった配列と FADF_FIXEDSIZE の配列は DISP_E_ARRAYISLOCKED。他は、データを新しい大きさの新しいブロックへ写し、増えた所は 0。記述と
//! 同じブロックのデータは、増えなければ動かさず、増えれば別のブロックへ出て FADF_CREATEVECTOR を失う。データの無い配列は、元が 0 バイト
//! のときだけ作り直せる。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Oleaut32;
use crate::work::{Called, Op, Errand, start};

use sake_oleaut32_core::descriptor::{Elements, Job, detached};
use sake_oleaut32_core::layout::{self, Bound, CREATE_VECTOR, FIXED_SIZE, Redim, size};
use super::{Array, DISP_E_ARRAYISLOCKED, E_INVALIDARG, E_OUTOFMEMORY, Stop, block, bounds_at, bytes_at, failed, free, put};

/// 作り直す関数。
pub static APIS: [Api; 1] = [
    api!(Oleaut32, "SafeArrayRedim", safe_array_redim),
];

/// 決まった作り直し。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) struct Change {
    #[save(1)]
    array: Array,
    /// 新しい最後の次元の範囲。
    #[save(2)]
    bound: Bound,
    /// 今のデータの大きさ。
    #[save(3)]
    old: u32,
    /// 新しいデータの大きさ。
    #[save(4)]
    new: u32,
}

/// 番地 `array` の配列の最後の次元を、番地 `bound` の範囲にする手順を積む。
///
/// # 契約
/// - 拒む: NULL と、要素の在るはずのデータの無い配列は E_INVALIDARG、作り直せない配列は DISP_E_ARRAYISLOCKED、大きすぎれば E_OUTOFMEMORY の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 落ちる要素の持つものを番地の順に放してから [`resize`]。最後のエラーは 0 @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
fn change(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, bound: u32) -> Result<(), Stop> {
    if bound == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if array.locks != 0 || array.has(FIXED_SIZE) {
        return Err(failed(DISP_E_ARRAYISLOCKED));
    }
    let wanted = bounds_at(ctx, Va::new(bound), 1)?;
    let &[bound] = wanted.as_slice() else { return Err(failed(E_INVALIDARG)) };
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let after: Vec<Bound> = wanted.iter().chain(bounds.iter().skip(1)).copied().collect();
    let (Some(old), Some(new)) = (size(array.element, &bounds), size(array.element, &after)) else {
        return Err(failed(E_OUTOFMEMORY));
    };
    work.next(&[Op::Resize(Change { array, bound, old, new })]);
    if array.data != 0 && let Some(owned) = array.owned(work.api())? {
        work.next(&[Op::Elements(Elements::new(owned, array.stored(), new..old, Job::Drop))]);
    }
    Ok(())
}

/// 落ちる要素を放し終えた配列を作り直す。
///
/// # 契約
/// - 拒む: 要素の在るはずのデータの無い配列は E_INVALIDARG、取れなければ E_OUTOFMEMORY の答え。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Change) -> Result<(), Stop>)]
pub(crate) fn resize(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, change: Change) -> Result<(), Stop> {
    let Change { array, bound, old, new } = change;
    let data = match (array.data, array.has(CREATE_VECTOR)) {
        (0, _) => layout::Data::Absent,
        (_, true) => layout::Data::Beside,
        (_, false) => layout::Data::Apart,
    };
    match layout::redim(data, layout::Resize { old, new }) {
        Redim::Missing => return Err(failed(E_INVALIDARG)),
        Redim::Keep => {}
        Redim::Move => moved(ctx, api, array, old, new)?,
    }
    put(ctx, array.bounds(), &bound.to_bytes())
}

/// 配列 `array` の `old` バイトのデータを、`new` バイトの新しいブロックへ移す。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答えで、最後のエラーは、記述と同じブロックのデータなら ERROR_NOT_ENOUGH_MEMORY、他は 0。kome の失敗なら `End`
/// - 後: 初めの `new` バイトまでを写し、増えた所は 0。元のブロックは放した @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Array, u32, u32) -> Result<(), Stop>)]
fn moved(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: Array, old: u32, new: u32) -> Result<(), Stop> {
    let vector = array.has(CREATE_VECTOR);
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
            array.set_features(ctx, detached(array.features))?;
        } else {
            free(ctx, api, array.data)?;
        }
    }
    array.set_data(ctx, data)
}

/// `SafeArrayRedim(配列, 新しい範囲)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`change`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
fn safe_array_redim(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, bound): (Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayRedim);
    let first = change(ctx, &mut work, array.get(), bound.get());
    start(ctx, work, first)
}
