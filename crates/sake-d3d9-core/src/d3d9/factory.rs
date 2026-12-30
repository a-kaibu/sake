//! IDirect3D9 のアダプターへの問いの方法。
//!
//! 実機 (guest/d3d9caps.golden): アダプターは一つ。無いアダプターへの問いの多くは INVALIDCALL。

use sake_winapi::args::{Bool32, ComObject, D3dFormat, Flags, Index, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::adapter::{ConversionQuery, Tables};
use super::calling::{kind, refused, write_words};
use super::cases::D3d9Case;
use super::object::{Kind, Private};
use crate::common::queries::{DepthQuery, DeviceType, FormatQuery, SampleQuery, TypeQuery, Wanted};
use crate::common::{self, D3D_OK, INVALIDCALL, table::Table};

#[cfg(test)]
mod tests;

/// この方法の借りる状態。
pub struct Adapters<'a> {
    /// オブジェクトの表。
    pub objects: &'a Table<Kind, Private>,
    /// 測った答えの表。
    pub tables: &'a Tables,
    /// ただ一つの画面のハンドル。
    pub monitor: u32,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `this` が IDirect3D9 であることを確かめる。
///
/// # 契約
/// - 拒む: IDirect3D9 でなければ止まる
/// - 後: `this` は IDirect3D9 @test(tests::only_a_factory_answers)
pub(super) fn factory(objects: &Table<Kind, Private>, this: ComObject) -> Result<(), Halt> {
    if matches!(kind(objects, this.0)?, Kind::Factory) { Ok(()) } else { Err(refused(D3d9Case::NotFactory)) }
}

/// 表の答え。
fn answered(answer: Option<common::Answer>) -> Result<Answer, Halt> {
    answer.map(|answer| Answer::new(answer.code())).ok_or_else(|| refused(D3d9Case::UnmeasuredCheck))
}

/// アダプター 0 への問いの答え。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない問いなら止まる
/// - 後: 無いアダプターは INVALIDCALL、他は `answer` の番号 @test(tests::only_a_factory_answers)
fn checked(objects: &Table<Kind, Private>, this: ComObject, adapter: Index, answer: Option<common::Answer>) -> Result<Answer, Halt> {
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    answered(answer)
}

/// IDirect3D9::GetAdapterCount — 画面は一つ。
///
/// # 契約
/// - 拒む: IDirect3D9 でなければ止まる
/// - 後: 1 @test(tests::only_a_factory_answers)
pub fn get_adapter_count(state: Adapters<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    Ok(Answer::new(1))
}

/// IDirect3D9::GetAdapterIdentifier。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない旗、書けない出力先なら止まる
/// - 後: 旗 0 と D3DENUM_WHQL_LEVEL なら D3DADAPTER_IDENTIFIER9 を書いて D3D_OK、旗 1 と無いアダプターは INVALIDCALL @test(tests::the_identifier_is_written)
pub fn get_adapter_identifier(state: Adapters<'_>, (this, adapter, flags, out): (ComObject, Index, Flags, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    if adapter.0 != 0 || flags.0 == 1 {
        return Ok(Answer::new(INVALIDCALL));
    }
    let bytes = tables.identifier(flags.0).ok_or_else(|| refused(D3d9Case::IdentifierFlags))?;
    guest.write(out, &bytes).map_err(|_| refused(D3d9Case::UnwritableOut))?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3D9::GetAdapterModeCount。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない形式なら止まる
/// - 後: 形式の表示モードの数。無いアダプターは 0 @test(tests::modes_are_listed)
pub fn get_adapter_mode_count(state: Adapters<'_>, (this, adapter, format): (ComObject, Index, D3dFormat)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(0));
    }
    Ok(Answer::new(state.tables.mode_count(format.0).ok_or_else(|| refused(D3d9Case::UnmeasuredCheck))?))
}

/// IDirect3D9::EnumAdapterModes。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない形式、書けない出力先なら止まる
/// - 後: 在る番号なら D3DDISPLAYMODE を書いて D3D_OK、無いアダプターか番号なら INVALIDCALL @test(tests::modes_are_listed)
pub fn enum_adapter_modes(state: Adapters<'_>, (this, adapter, format, index, out): (ComObject, Index, D3dFormat, Index, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    tables.mode_count(format.0).ok_or_else(|| refused(D3d9Case::UnmeasuredCheck))?;
    let Some(words) = tables.mode(format, index).filter(|_| adapter.0 == 0) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3D9::GetAdapterDisplayMode。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、書けない出力先なら止まる
/// - 後: 今の表示モードを書いて D3D_OK。無いアダプターは INVALIDCALL @test(tests::modes_are_listed)
pub fn get_adapter_display_mode(state: Adapters<'_>, (this, adapter, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    write_words(&mut guest, out, &tables.display_mode)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3D9::CheckDeviceType。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_device_type(state: Adapters<'_>, (this, adapter, kind, display, back, windowed): (ComObject, Index, ValueType, D3dFormat, D3dFormat, Bool32)) -> Result<Answer, Halt> {
    checked(state.objects, this, adapter, state.tables.device_type(TypeQuery { device: DeviceType(kind.0), display: display.0, back: back.0, windowed: windowed.0 != 0 }))
}

/// IDirect3D9::CheckDeviceFormat。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_device_format(state: Adapters<'_>, (this, adapter, kind, display, usage, resource, format): (ComObject, Index, ValueType, D3dFormat, Flags, ValueType, D3dFormat)) -> Result<Answer, Halt> {
    checked(state.objects, this, adapter, state.tables.columns.device_format(FormatQuery { device: DeviceType(kind.0), display: display.0, wanted: Wanted { usage: usage.0, resource: resource.0, format: format.0 } }))
}

/// IDirect3D9::CheckDeviceMultiSampleType。質の数の出力先は NULL でも良い。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない組、書けない出力先なら止まる
/// - 後: 実機の答えと質の数。無いアダプターは INVALIDCALL @test(tests::the_quality_is_written_when_asked)
pub fn check_device_multi_sample_type(state: Adapters<'_>, (this, adapter, kind, format, windowed, count, out): (ComObject, Index, ValueType, D3dFormat, Bool32, ValueType, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    let query = SampleQuery { device: DeviceType(kind.0), format: format.0, windowed: windowed.0 != 0, count: count.0 };
    let (answer, quality) = tables.samples(query).ok_or_else(|| refused(D3d9Case::UnmeasuredCheck))?;
    if out.get() != 0 {
        write_words(&mut guest, out, &[quality])?;
    }
    Ok(Answer::new(answer.code()))
}

/// IDirect3D9::CheckDepthStencilMatch。
///
/// # 契約
/// - 拒む: IDirect3D9 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_depth_stencil_match(state: Adapters<'_>, (this, adapter, kind, display, target, depth): (ComObject, Index, ValueType, D3dFormat, D3dFormat, D3dFormat)) -> Result<Answer, Halt> {
    checked(state.objects, this, adapter, state.tables.columns.depth_match(DepthQuery { device: DeviceType(kind.0), display: display.0, target: target.0, depth: depth.0 }))
}

/// IDirect3D9::CheckDeviceFormatConversion。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、0 番でないアダプター、測っていない組なら止まる
/// - 後: 実機の答え @test(tests::only_a_factory_answers)
pub fn check_device_format_conversion(state: Adapters<'_>, (this, adapter, kind, source, target): (ComObject, Index, ValueType, D3dFormat, D3dFormat)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    if adapter.0 != 0 {
        return Err(refused(D3d9Case::UnmeasuredCheck));
    }
    answered(state.tables.conversion(ConversionQuery { device: DeviceType(kind.0), source: source.0, target: target.0 }))
}

/// IDirect3D9::GetDeviceCaps。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、測っていない装置の種類、書けない出力先なら止まる
/// - 後: 装置の種類の D3DCAPS9 (拒む種類なら全て 0) と答え。無いアダプターは INVALIDCALL で何も書かない @test(tests::caps_are_written)
pub fn get_adapter_caps(state: Adapters<'_>, (this, adapter, kind, out): (ComObject, Index, ValueType, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    let caps = tables.adapter_caps(DeviceType(kind.0)).ok_or_else(|| refused(D3d9Case::UnmeasuredCheck))?;
    write_words(&mut guest, out, &caps.words)?;
    Ok(Answer::new(caps.answer.code()))
}

/// IDirect3D9::GetAdapterMonitor。
///
/// # 契約
/// - 拒む: IDirect3D9 でなければ止まる
/// - 後: ただ一つの画面。無いアダプターは NULL @test(tests::only_a_factory_answers)
pub fn get_adapter_monitor(state: Adapters<'_>, (this, adapter): (ComObject, Index)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    Ok(Answer::new(if adapter.0 == 0 { state.monitor } else { 0 }))
}
