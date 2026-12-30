//! 装置 (ID2D1Device) と装置の文脈の、設定を読み書きする方法。判定は [`crate::query`] と [`Modes`]。

use sake_winapi::args::{ComObject, EnumNumber, Millis};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};

use crate::References;
use crate::cases::D2d1Case;
use crate::drawing::{given, put, refused, words};
use crate::query::{Controls, format_supported, precision_supported};
use crate::state::Modes;

#[cfg(test)]
mod tests;

/// 装置の設定。
pub struct Device<'a> {
    /// テクスチャのメモリの上限 (バイト)。
    pub memory: &'a mut u64,
    /// SetRenderingPriority の数。
    pub priority: &'a mut u32,
    /// 色付きの文字を蓄えるメモリの上限 (バイト)。
    pub glyph_memory: &'a mut u64,
}

/// 描画先の、装置の文脈の方法が読み書きする値。
pub struct Context<'a> {
    /// 属する装置のポインタ。
    pub owner: u32,
    /// 描く先のビットマップのポインタ。無ければ `None`。
    pub bitmap: Option<u32>,
    /// 混ぜ方と長さの単位。
    pub modes: &'a mut Modes,
    /// 描き方。
    pub controls: &'a mut Controls,
}

/// 装置と描画先を番地で引く。
pub trait Devices: References {
    /// 番地 `at` の装置。
    fn device(&mut self, at: u32) -> Option<Device<'_>>;
    /// 番地 `at` の描画先。
    fn context(&mut self, at: u32) -> Option<Context<'_>>;
}

/// 設定の方法の借りる状態。
pub struct Settings<'a> {
    /// 装置と描画先。
    pub devices: &'a mut dyn Devices,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 番地 `this` の装置。
fn device(devices: &mut dyn Devices, this: ComObject) -> Result<Device<'_>, Halt> {
    devices.device(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 番地 `this` の描画先。
fn context(devices: &mut dyn Devices, this: ComObject) -> Result<Context<'_>, Halt> {
    devices.context(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 物 `held` の参照を一つ増やして、番地 `out` に書く。
fn handed(mut settings: Settings<'_>, held: u32, out: Va) -> Result<Answer, Halt> {
    settings.devices.add_ref(held)?;
    settings.guest.write(out, &held.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// ID2D1Device::SetMaximumTextureMemory。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 渡した 64 ビットの数を持つ @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2ddevice::the_default_host_matches_windows)
pub fn set_maximum_texture_memory(settings: Settings<'_>, (this, bytes): (ComObject, LargeInteger)) -> Result<Answer, Halt> {
    *device(settings.devices, this)?.memory = bytes.0;
    Ok(Answer::new(0))
}

/// ID2D1Device::GetMaximumTextureMemory。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 最後に設定した 64 ビットの数 @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2ddevice::the_default_host_matches_windows)
pub fn get_maximum_texture_memory(settings: Settings<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::wide(None, *device(settings.devices, this)?.memory))
}

/// ID2D1Device::SetMaximumColorGlyphCacheMemory。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 渡した 64 ビットの数をそのまま持つ @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn set_glyph_memory(settings: Settings<'_>, (this, bytes): (ComObject, LargeInteger)) -> Result<Answer, Halt> {
    *device(settings.devices, this)?.glyph_memory = bytes.0;
    Ok(Answer::new(0))
}

/// ID2D1Device::GetMaximumColorGlyphCacheMemory。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 最後に設定した 64 ビットの数 @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn get_glyph_memory(settings: Settings<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::wide(None, *device(settings.devices, this)?.glyph_memory))
}

/// ID2D1Device::SetRenderingPriority。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: どの数もそのまま持つ @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn set_rendering_priority(settings: Settings<'_>, (this, priority): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    *device(settings.devices, this)?.priority = priority.0;
    Ok(Answer::new(0))
}

/// ID2D1Device::GetRenderingPriority。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 最後に設定した数 @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn get_rendering_priority(settings: Settings<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(*device(settings.devices, this)?.priority))
}

/// ID2D1Device::ClearResources。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 何も変えない @test(sake_d2d1_core::settings::tests::devices_keep_their_settings) @test(sake::guests d2ddevice::the_default_host_matches_windows)
pub fn clear_resources(settings: Settings<'_>, (this, _idle): (ComObject, Millis)) -> Result<Answer, Halt> {
    device(settings.devices, this)?;
    Ok(Answer::new(0))
}

/// ID2D1DeviceContext::IsDxgiFormatSupported。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`format_supported`] の答え @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn is_dxgi_format_supported(settings: Settings<'_>, (this, format): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    context(settings.devices, this)?;
    Ok(Answer::new(u32::from(format_supported(format.0))))
}

/// ID2D1DeviceContext::IsBufferPrecisionSupported。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`precision_supported`] の答え @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn is_buffer_precision_supported(settings: Settings<'_>, (this, precision): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    context(settings.devices, this)?;
    Ok(Answer::new(u32::from(precision_supported(precision.0))))
}

/// ID2D1DeviceContext::SetRenderingControls。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 描き方は [`Controls::set`] @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn set_rendering_controls(mut settings: Settings<'_>, (this, asked): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[asked])?;
    let [precision, width, height] = words::<3>(&mut settings.guest, asked)?;
    let held = context(settings.devices, this)?;
    *held.controls = held.controls.set(Controls { precision, width, height });
    Ok(Answer::new(0))
}

/// ID2D1DeviceContext::GetRenderingControls。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 持つ描き方を書いて 0 @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dquery::the_default_host_matches_windows)
pub fn get_rendering_controls(mut settings: Settings<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Controls { precision, width, height } = *context(settings.devices, this)?.controls;
    put(&mut settings.guest, out, &[precision, width, height])?;
    Ok(Answer::new(0))
}

/// ID2D1DeviceContext::SetPrimitiveBlend。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`Modes::blending`] の混ぜ方 @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dcontext::the_default_host_matches_windows)
pub fn set_primitive_blend(settings: Settings<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    let held = context(settings.devices, this)?;
    *held.modes = held.modes.blending(value.0);
    Ok(Answer::new(0))
}

/// ID2D1DeviceContext::GetPrimitiveBlend。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: 混ぜ方の番号 @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dcontext::the_default_host_matches_windows)
pub fn get_primitive_blend(settings: Settings<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let [value, _] = context(settings.devices, this)?.modes.numbers();
    Ok(Answer::new(value))
}

/// ID2D1DeviceContext::SetUnitMode。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: [`Modes::measuring`] の長さの単位 @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dcontext::the_default_host_matches_windows)
pub fn set_unit_mode(settings: Settings<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    let held = context(settings.devices, this)?;
    *held.modes = held.modes.measuring(value.0);
    Ok(Answer::new(0))
}

/// ID2D1DeviceContext::GetUnitMode。
///
/// # 契約
/// - 拒む: 描画先でない
/// - 後: 長さの単位の番号 @test(sake_d2d1_core::settings::tests::contexts_answer_their_values) @test(sake::guests d2dcontext::the_default_host_matches_windows)
pub fn get_unit_mode(settings: Settings<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let [_, value] = context(settings.devices, this)?.modes.numbers();
    Ok(Answer::new(value))
}

/// ID2D1DeviceContext::GetDevice。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 装置の参照を一つ増やしてポインタを書く @test(sake_d2d1_core::settings::tests::objects_are_handed) @test(sake::guests d2dcontext::the_default_host_matches_windows)
pub fn get_device(settings: Settings<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let owner = context(settings.devices, this)?.owner;
    handed(settings, owner, out)
}

/// ID2D1DeviceContext::GetTarget。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の番地
/// - 後: 描く先のビットマップの参照を一つ増やしてポインタを書く。無ければ NULL @test(sake_d2d1_core::settings::tests::objects_are_handed) @test(sake::guests d2dcontext::the_default_host_matches_windows)
pub fn get_target(mut settings: Settings<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    if let Some(bitmap) = context(settings.devices, this)?.bitmap {
        return handed(settings, bitmap, out);
    }
    put(&mut settings.guest, out, &[0])?;
    Ok(Answer::new(0))
}
