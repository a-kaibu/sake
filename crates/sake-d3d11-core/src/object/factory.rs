//! 工場の、ホストの画面や窓を見ない方法。
//!
//! 実機 (guest/dxgifirst.golden・dxgimore.golden)。

use sake_winapi::args::{Capacity, ComObject, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::describing::Described;
use super::lookup;
use crate::cases::D3d11CoreCase;
use crate::lives::Objects;

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;
/// GetSharedResourceAdapterLuid が、共有のハンドルでない値に答える値。
const NOT_SHARED: u32 = 0x8876_0873;

/// 面 `this` が工場であることを確かめる。
fn factory(objects: &Objects<Kind>, this: u32) -> Result<(), Halt> {
    let id = objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    if !matches!(lookup::object_of(objects, id)?.kind, Kind::Factory { .. }) {
        return Err(Halt::Refused(D3d11CoreCase::NotFactory.into()));
    }
    Ok(())
}

/// IDXGIFactory1::IsCurrent。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: アダプタは変わらないので TRUE @test(sake_d3d11_core::object::factory::tests::a_factory_stays_current) @test(sake::guests dxgimore::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn is_current(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    factory(view.objects, this.0)?;
    Ok(Answer::new(1))
}

/// IDXGIFactory2::IsWindowedStereoEnabled。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: FALSE @test(sake_d3d11_core::object::factory::tests::a_factory_stays_current) @test(sake::guests dxgimore::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn is_windowed_stereo_enabled(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    none(&view, this)
}

/// 工場に、持っていないもの (立体表示・作る時の旗) を 0 と答える。
fn none(view: &Described<'_>, this: ComObject) -> Result<Answer, Halt> {
    factory(view.objects, this.0)?;
    Ok(Answer::new(0))
}

/// IDXGIFactory::GetWindowAssociation。
///
/// # 契約
/// - 拒む: 工場でない、書けない出力先
/// - 後: NULL を書いて S_OK @test(sake_d3d11_core::object::factory::tests::a_factory_stays_current) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_window_association(mut view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    factory(view.objects, this.0)?;
    view.guest.write(out, &0u32.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// IDXGIFactory::CreateSoftwareAdapter。
///
/// # 契約
/// - 拒む: 工場でない、モジュールを渡す、書けない出力先
/// - 後: DXGI_ERROR_INVALID_CALL。出力先があれば NULL を書く @test(sake_d3d11_core::object::factory::tests::a_software_adapter_is_not_made) @test(sake::guests dxgimore::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn create_software_adapter(mut view: Described<'_>, (this, module, out): (ComObject, Handle, Va)) -> Result<Answer, Halt> {
    factory(view.objects, this.0)?;
    if module.0 != 0 {
        return Err(Halt::Refused(D3d11CoreCase::SoftwareModule.into()));
    }
    if out.get() != 0 {
        view.guest.write(out, &0u32.to_le_bytes())?;
    }
    Ok(Answer::new(INVALID_CALL))
}

/// IDXGIFactory2::GetSharedResourceAdapterLuid。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: ハンドルか出力先が NULL なら DXGI_ERROR_INVALID_CALL。他の値は共有のハンドルでないと答える @test(sake_d3d11_core::object::factory::tests::a_shared_luid_needs_a_handle) @test(sake::guests dxgimore::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn shared_resource_adapter_luid(view: Described<'_>, (this, resource, out): (ComObject, Handle, Va)) -> Result<Answer, Halt> {
    factory(view.objects, this.0)?;
    Ok(Answer::new(if resource.0 == 0 || out.get() == 0 { INVALID_CALL } else { NOT_SHARED }))
}

sake_winapi::word_args!(u32, |raw| raw;
    /// DXGI_FEATURE。
    Feature,
);
sake_winapi::portable_low!(Feature);

/// IDXGIFactory3::GetCreationFlags。
///
/// # 契約
/// - 拒む: 工場でない
/// - 後: 旗を付けて作る工場は無いので 0 @test(sake_d3d11_core::object::factory::tests::only_tearing_is_a_feature) @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn creation_flags(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    none(&view, this)
}

/// DXGI_FEATURE_PRESENT_ALLOW_TEARING。
const TEARING: u32 = 0;

/// IDXGIFactory5::CheckFeatureSupport。
///
/// # 契約
/// - 拒む: 工場でない、書けない出力先
/// - 後: DXGI_FEATURE_PRESENT_ALLOW_TEARING を 4 バイトで尋ねれば TRUE を書いて S_OK。他は何も書かず DXGI_ERROR_INVALID_CALL @test(sake_d3d11_core::object::factory::tests::only_tearing_is_a_feature) @test(sake::guests dxgilater::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_feature_support(mut view: Described<'_>, (this, feature, data, size): (ComObject, Feature, Va, Capacity)) -> Result<Answer, Halt> {
    factory(view.objects, this.0)?;
    if feature.0 != TEARING || size.0 != 4 {
        return Ok(Answer::new(INVALID_CALL));
    }
    view.guest.write(data, &1u32.to_le_bytes())?;
    Ok(Answer::new(0))
}

mod founding;
pub use founding::{CreateDxgiFactory, CreateDxgiFactory1, Founding, Marking};
#[cfg(test)]
mod tests;
