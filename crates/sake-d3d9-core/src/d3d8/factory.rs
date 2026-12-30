//! IDirect3D8 のアダプターへの問いの方法。
//!
//! 実機 (guest/d3d8caps.golden): アダプターは一つ。無いアダプターへの問いは INVALIDCALL。

use sake_winapi::args::{Bool32, ComObject, D3dFormat, Flags, Index, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::adapter::{IDENTIFIER, Tables};
use crate::common::queries::{DepthQuery, DeviceType, FormatQuery, SampleQuery, TypeQuery, Wanted};
use super::cases::D3d8Case;
use super::resource::Described;
use super::words::write_words;
use crate::common::{self, D3D_OK, INVALIDCALL, table::Table};

#[cfg(test)]
mod tests;

/// この方法の借りる状態。
pub struct Adapters<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a Table<K>,
    /// 測った答えの表。
    pub tables: &'a Tables,
    /// 今の表示モード (幅・高さ・更新の速さ・形式)。
    pub shown: [u32; 4],
    /// ただ一つの画面のハンドル。
    pub monitor: u32,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `this` が IDirect3D8 であることを確かめる。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ止まる
/// - 後: `this` は IDirect3D8 @test(tests::only_a_factory_answers)
fn factory<K: Described>(objects: &Table<K>, this: ComObject) -> Result<(), Halt> {
    if objects.get(&this.0).is_some_and(|object| object.kind.is_factory()) { Ok(()) } else { Err(Halt::Refused(D3d8Case::NotDirect3dObject.into())) }
}

/// アダプター 0 への問いの答え。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない問いなら止まる
/// - 後: 無いアダプターは INVALIDCALL、他は `answer` の番号 @test(tests::only_a_factory_answers)
fn answered<K: Described>(objects: &Table<K>, this: ComObject, adapter: Index, answer: Option<common::Answer>) -> Result<Answer, Halt> {
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    answer.map(|answer| Answer::new(answer.code())).ok_or(Halt::Refused(D3d8Case::UnmeasuredCheck.into()))
}

/// IDirect3D8::RegisterSoftwareDevice — 登録できるソフトウェアの装置は無い。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ止まる
/// - 後: INVALIDCALL @test(tests::only_a_factory_answers)
pub fn register_software_device<K: Described>(state: Adapters<'_, K>, (this, _routine): (ComObject, Va)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    Ok(Answer::new(INVALIDCALL))
}

/// IDirect3D8::GetAdapterCount — 画面は一つ。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ止まる
/// - 後: 1 @test(tests::only_a_factory_answers)
pub fn get_adapter_count<K: Described>(state: Adapters<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    Ok(Answer::new(1))
}

/// IDirect3D8::GetAdapterIdentifier。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、書けない出力先なら止まる
/// - 後: 受ける旗なら D3DADAPTER_IDENTIFIER8 を書いて D3D_OK、他の旗と無いアダプターは全て 0 を書いて INVALIDCALL @test(tests::the_identifier_is_written_or_zeroed)
pub fn get_adapter_identifier<K: Described>(state: Adapters<'_, K>, (this, adapter, flags, out): (ComObject, Index, Flags, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    let known = if adapter.0 == 0 { tables.identifier(flags.0) } else { None };
    let (bytes, answer) = match known {
        Some(bytes) => (bytes, D3D_OK),
        None => ([0; IDENTIFIER], INVALIDCALL),
    };
    guest.write(out, &bytes).map_err(|_| Halt::Refused(D3d8Case::UnwritableOut.into()))?;
    Ok(Answer::new(answer))
}

/// IDirect3D8::GetAdapterModeCount。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ止まる
/// - 後: 表示モードの数。無いアダプターは 0 @test(tests::modes_are_listed)
pub fn get_adapter_mode_count<K: Described>(state: Adapters<'_, K>, (this, adapter): (ComObject, Index)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    Ok(Answer::new(if adapter.0 == 0 { state.tables.mode_count() } else { 0 }))
}

/// IDirect3D8::EnumAdapterModes。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、書けない出力先なら止まる
/// - 後: 在る番号なら D3DDISPLAYMODE を書いて D3D_OK、無いアダプターか番号なら INVALIDCALL @test(tests::modes_are_listed)
pub fn enum_adapter_modes<K: Described>(state: Adapters<'_, K>, (this, adapter, index, out): (ComObject, Index, Index, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    let Some(words) = tables.mode(index.0).filter(|_| adapter.0 == 0) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3D8::GetAdapterDisplayMode。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、書けない出力先なら止まる
/// - 後: 今の表示モードを書いて D3D_OK。無いアダプターは INVALIDCALL @test(tests::modes_are_listed)
pub fn get_adapter_display_mode<K: Described>(state: Adapters<'_, K>, (this, adapter, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, shown, mut guest, .. } = state;
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    write_words(&mut guest, out, &shown)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3D8::CheckDeviceType。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_device_type<K: Described>(state: Adapters<'_, K>, (this, adapter, kind, display, back, windowed): (ComObject, Index, ValueType, D3dFormat, D3dFormat, Bool32)) -> Result<Answer, Halt> {
    answered(state.objects, this, adapter, state.tables.device_type(TypeQuery { device: DeviceType(kind.0), display: display.0, back: back.0, windowed: windowed.0 != 0 }))
}

/// IDirect3D8::CheckDeviceFormat。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_device_format<K: Described>(state: Adapters<'_, K>, (this, adapter, kind, display, usage, resource, format): (ComObject, Index, ValueType, D3dFormat, Flags, ValueType, D3dFormat)) -> Result<Answer, Halt> {
    answered(state.objects, this, adapter, state.tables.columns.device_format(FormatQuery { device: DeviceType(kind.0), display: display.0, wanted: Wanted { usage: usage.0, resource: resource.0, format: format.0 } }))
}

/// IDirect3D8::CheckDeviceMultiSampleType。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_device_multi_sample_type<K: Described>(state: Adapters<'_, K>, (this, adapter, kind, format, windowed, count): (ComObject, Index, ValueType, D3dFormat, Bool32, ValueType)) -> Result<Answer, Halt> {
    answered(state.objects, this, adapter, state.tables.samples(SampleQuery { device: DeviceType(kind.0), format: format.0, windowed: windowed.0 != 0, count: count.0 }))
}

/// IDirect3D8::CheckDepthStencilMatch。
///
/// # 契約
/// - 拒む: IDirect3D8 でないか、測っていない組なら止まる
/// - 後: 実機の答え。無いアダプターは INVALIDCALL @test(tests::only_a_factory_answers)
pub fn check_depth_stencil_match<K: Described>(state: Adapters<'_, K>, (this, adapter, kind, display, target, depth): (ComObject, Index, ValueType, D3dFormat, D3dFormat, D3dFormat)) -> Result<Answer, Halt> {
    answered(state.objects, this, adapter, state.tables.columns.depth_match(DepthQuery { device: DeviceType(kind.0), display: display.0, target: target.0, depth: depth.0 }))
}

/// IDirect3D8::GetDeviceCaps。
///
/// # 契約
/// - 拒む: IDirect3D8 でない、測っていない装置の種類、書けない出力先なら止まる
/// - 後: 装置の種類の D3DCAPS8 (拒む種類なら全て 0) と答え。無いアダプターは INVALIDCALL で何も書かない @test(tests::caps_are_written)
pub fn get_adapter_caps<K: Described>(state: Adapters<'_, K>, (this, adapter, kind, out): (ComObject, Index, ValueType, Va)) -> Result<Answer, Halt> {
    let Adapters { objects, tables, mut guest, .. } = state;
    factory(objects, this)?;
    if adapter.0 != 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    let caps = tables.adapter_caps(DeviceType(kind.0)).ok_or(Halt::Refused(D3d8Case::UnmeasuredCheck.into()))?;
    write_words(&mut guest, out, &caps.words)?;
    Ok(Answer::new(caps.answer.code()))
}

/// IDirect3D8::GetAdapterMonitor。
///
/// # 契約
/// - 拒む: IDirect3D8 でなければ止まる
/// - 後: ただ一つの画面。無いアダプターは NULL @test(tests::only_a_factory_answers)
pub fn get_adapter_monitor<K: Described>(state: Adapters<'_, K>, (this, adapter): (ComObject, Index)) -> Result<Answer, Halt> {
    factory(state.objects, this)?;
    Ok(Answer::new(if adapter.0 == 0 { state.monitor } else { 0 }))
}
