//! 装置と装置の文脈に尋ねる値。判定は [`sake_d2d1_core::query`]。

use super::D2d1;
use super::cases::D2d1Case;
use super::device::device;
use super::target::{change, optional, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, HighHalf, LowHalf};
use sake::win::ctx::Ctx;
use sake_d2d1_core::places::Halves;
use sake_d2d1_core::query::{Controls, format_supported, precision_supported};

/// ID2D1DeviceContext::IsDxgiFormatSupported。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: [`format_supported`] の答え @test(sake::guests d2dquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn is_dxgi_format_supported(ctx: &mut Ctx<'_, '_, D2d1>, (this, format): (ComObject, EnumNumber)) -> Result<Reply, End> {
    target(ctx.dll(), "ID2D1DeviceContext::IsDxgiFormatSupported", this.0)?;
    Ok(Reply::Return(u32::from(format_supported(format.0))))
}

/// ID2D1DeviceContext::IsBufferPrecisionSupported。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: [`precision_supported`] の答え @test(sake::guests d2dquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn is_buffer_precision_supported(ctx: &mut Ctx<'_, '_, D2d1>, (this, precision): (ComObject, EnumNumber)) -> Result<Reply, End> {
    target(ctx.dll(), "ID2D1DeviceContext::IsBufferPrecisionSupported", this.0)?;
    Ok(Reply::Return(u32::from(precision_supported(precision.0))))
}

/// ID2D1DeviceContext::SetRenderingControls。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 描き方は [`Controls::set`] @test(sake::guests d2dquery::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_rendering_controls(ctx: &mut Ctx<'_, '_, D2d1>, (this, asked): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::SetRenderingControls";
    let [precision, width, height] = match optional::<3>(ctx, asked)? {
        Ok(Some(asked)) => asked,
        Ok(None) => return Err(unsupported(API, D2d1Case::NullPointer)),
        Err(raised) => return Ok(raised),
    };
    let held = change(ctx, API, this.0)?;
    held.controls = held.controls.set(Controls { precision, width, height });
    Ok(Reply::Return(0))
}

/// ID2D1Device::GetRenderingPriority。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: 最後に設定した数。初めは 0 @test(sake::guests d2dquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_rendering_priority(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(device(ctx.dll_mut(), "ID2D1Device::GetRenderingPriority", this.0)?.priority))
}

/// ID2D1Device::SetRenderingPriority。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: どの数もそのまま持つ @test(sake::guests d2dquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_rendering_priority(ctx: &mut Ctx<'_, '_, D2d1>, (this, priority): (ComObject, EnumNumber)) -> Result<Reply, End> {
    device(ctx.dll_mut(), "ID2D1Device::SetRenderingPriority", this.0)?.priority = priority.0;
    Ok(Reply::Return(0))
}

/// ID2D1Device::GetMaximumColorGlyphCacheMemory。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: 最後に設定した 64 ビットの数。初めは 32 MiB @test(sake::guests d2dquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_glyph_memory(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return64(device(ctx.dll_mut(), "ID2D1Device::GetMaximumColorGlyphCacheMemory", this.0)?.glyph_memory))
}

/// ID2D1Device::SetMaximumColorGlyphCacheMemory。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: 渡した 64 ビットの数 (下の語が `low`) をそのまま持つ @test(sake::guests d2dquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, LowHalf, HighHalf)) -> Result<Reply, End>)]
pub(super) fn set_glyph_memory(ctx: &mut Ctx<'_, '_, D2d1>, (this, low, high): (ComObject, LowHalf, HighHalf)) -> Result<Reply, End> {
    device(ctx.dll_mut(), "ID2D1Device::SetMaximumColorGlyphCacheMemory", this.0)?.glyph_memory = Halves { low: low.0, high: high.0 }.joined();
    Ok(Reply::Return(0))
}
