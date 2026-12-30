//! 管理の数 (acmMetrics)。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use sake_msacm32_core::metrics::{Facts, PRIORITY, Subject, measure};
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{AcmHandle, InfoClass};
use super::{Msacm32, own};
use super::driver::{AcmDriver, SUPPORT_CODEC, INVALHANDLE, INVALPARAM, NOERROR, Place, every, load, put};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 数の関数。
pub static APIS: [Api; 1] = [api!(Msacm32, "acmMetrics", acm_metrics)];

/// 並びを確かめて知らせた後の、駆動部 `object` の優先の順位の答え。最後のエラーは、知らせの間に変わったまま。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 今の並びの順位を書いて MMSYSERR_NOERROR。知らせの間に外した駆動部は MMSYSERR_INVALHANDLE @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32) -> Result<Reply, End>)]
pub(super) fn priority(ctx: &mut Ctx<'_, '_, Msacm32>, object: u32, out: u32) -> Result<Reply, End> {
    let state = &ctx.dll().handles;
    let own = state.own_facts(object).map(|facts| facts.priority);
    let Some(priority) = own.or(Place::listed(object).map(Place::priority)) else { return Ok(Reply::Return(INVALHANDLE)) };
    put(ctx, "acmMetrics", out, 0, priority)?;
    Ok(Reply::Return(NOERROR))
}

/// acmMetrics。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 知らないハンドルは MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、他は [`measure`] の答え @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で数を書けないことがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, InfoClass, Va)) -> Result<Reply, End>)]
fn acm_metrics(ctx: &mut Ctx<'_, '_, Msacm32>, (object, metric, out): (AcmHandle, InfoClass, Va)) -> Result<Reply, End> {
    let state = &ctx.dll().handles;
    let own = state.own_facts(object.0);
    let subject = if own.is_some() { state.own_subject(object.0).map(|subject| (subject, None)) } else { state.subject(object.0) };
    let Some((subject, place)) = subject else { return Ok(Reply::Return(INVALHANDLE)) };
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    load(ctx)?;
    if metric.0 == PRIORITY
        && matches!(subject, Subject::Listed)
        && let Some(reply) = own::refresh(ctx, own::Refreshed::Priority { object: object.0, out: out.get() })?
    {
        return Ok(reply);
    }
    let state = &ctx.dll().handles;
    let (mut codecs, mut converters, mut most) = (0u32, 0u32, state.own_largest(None).absent_default(Absent::Empty));
    for (_, driver) in every() {
        let kind = if driver.is_codec() { &mut codecs } else { &mut converters };
        *kind = kind.saturating_add(1);
        most = most.max(driver.largest());
    }
    let mut local = [0u32; 2];
    for (among, global) in [(true, false), (false, true)] {
        for (_, support) in state.own_ids(global) {
            let at = usize::from(support & SUPPORT_CODEC == 0);
            let count = if at == 0 { &mut codecs } else { &mut converters };
            *count = count.saturating_add(1);
            if among && let Some(count) = local.get_mut(at) {
                *count = count.saturating_add(1);
            }
        }
    }
    let built_in = place.and_then(Place::driver);
    let facts = Facts {
        codecs,
        converters,
        local,
        largest: own.map(|own| own.largest).absent_with(Absent::Declined, || built_in.map(AcmDriver::largest).absent(Absent::Unset, most)),
        support: own.map(|own| own.support).absent_with(Absent::Declined, || built_in.map(AcmDriver::support).absent(Absent::Unset, 0)),
        priority: own.map(|own| own.priority).absent_with(Absent::Declined, || place.map(Place::priority).absent(Absent::Unset, 0)),
    };
    let measure = measure(metric.0, subject, facts);
    if measure.clears {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if let Some(value) = measure.value {
        put(ctx, "acmMetrics", out.get(), 0, value)?;
    }
    Ok(Reply::Return(measure.answer))
}
