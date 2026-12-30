//! 装置の値を尋ねる方法と決める方法。
//!
//! 実機 (guest/d3d11device.golden・dxgiresource.golden・d3d10mt.golden・d3d11deferred.golden)。

use sake_winapi::args::{ComObject, Flags, Number, WorkOrder};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::child::Child;
use super::describing::Described;
use super::device::Device;
use super::lookup::{self, missing};
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;

/// ID3D11CounterInfo の答え: 依存するカウンタは無く、同時に測れる数は 0、検出できる並びの装置は 1。
const COUNTERS: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];

/// 面 `this` の装置の今の能力の段。状態を入れ替えた装置はその状態の段。
fn level_now(objects: &Objects<Kind>, this: u32) -> Result<u32, Halt> {
    let (id, device) = lookup::device(objects, this)?;
    let immediate = *lookup::object_of(objects, id)?.held().first().ok_or_else(|| missing("装置の直ちの文脈が無い"))?;
    let Some(current) = lookup::pipeline(objects, immediate)?.state else {
        return Ok(device.level());
    };
    let Kind::Child(Child::ContextState(stored)) = &lookup::object_of(objects, current)?.kind else {
        return Err(missing("文脈の状態の番号の相手が状態の物でない"));
    };
    Ok(stored.level)
}

/// ID3D11Device::GetFeatureLevel と ID3D10Device1::GetFeatureLevel。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 今の状態の能力の段。状態を入れ替えていなければ作ったときの段 @test(sake_d3d11_core::object::settings::tests::a_device_tells_how_it_was_made) @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_feature_level(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(level_now(view.objects, this.0)?))
}

/// ID3D11Device::GetCreationFlags。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 作ったときの旗 @test(sake_d3d11_core::object::settings::tests::a_device_tells_how_it_was_made) @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_creation_flags(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(lookup::device(view.objects, this.0)?.1.flags))
}

/// ID3D11Device::GetExceptionMode。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 最後に受けた旗 @test(sake_d3d11_core::object::settings::tests::a_setting_is_kept_when_in_range) @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_exception_mode(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(lookup::device(view.objects, this.0)?.1.raise))
}

/// ID3D11Device::GetDeviceRemovedReason と IDXGIDevice3::Trim: 装置なら 0 を返すだけ。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 0 (装置は無くならないので理由は S_OK、Trim は返す物が無い) @test(sake_d3d11_core::object::settings::tests::a_device_tells_how_it_was_made) @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgiresource::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn succeed_on_device(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    Ok(Answer::new(0))
}

/// ID3D11CommandList::GetContextFlags。
///
/// # 契約
/// - 拒む: コマンドの並びでない
/// - 後: 0 @test(sake_d3d11_core::object::settings::tests::only_a_command_list_has_context_flags) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_list_flags(view: Described<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let id = view.objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    if !matches!(&lookup::object_of(view.objects, id)?.kind, Kind::Child(Child::List(_))) {
        return Err(Halt::Refused(D3d11CoreCase::NotCommandList.into()));
    }
    Ok(Answer::new(0))
}

/// ID3D11Device::CheckCounterInfo。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先
/// - 後: 依存するカウンタの無い答え @test(sake_d3d11_core::object::settings::tests::a_device_tells_how_it_was_made) @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn check_counter_info(mut view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    view.guest.write(out, &COUNTERS)?;
    Ok(Answer::new(0))
}

/// ID3D10Device1::GetTextFilterSize。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先
/// - 後: NULL でない出力先へ 0 @test(sake_d3d11_core::object::settings::tests::the_text_filter_size_is_nothing) @test(sake::guests d3d10lim::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_text_filter_size10(mut view: Described<'_>, (this, width, height): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    for out in [width, height] {
        if out.get() != 0 {
            view.guest.write(out, &0u32.to_le_bytes())?;
        }
    }
    Ok(Answer::new(0))
}

/// ID3D10Device1::SetTextFilterSize。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 何も持たない @test(sake_d3d11_core::object::settings::tests::the_text_filter_size_is_nothing) @test(sake::guests d3d10lim::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_text_filter_size10(view: Described<'_>, (this, _width, _height): (ComObject, Number, Number)) -> Result<Answer, Halt> {
    lookup::device(view.objects, this.0)?;
    Ok(Answer::new(0))
}

/// 値を書いて S_OK。出力先が NULL なら `refusal`。
fn told(mut view: Described<'_>, out: Va, value: [u8; 4], refusal: u32) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(refusal));
    }
    view.guest.write(out, &value)?;
    Ok(Answer::new(0))
}

/// IDXGIDevice::GetGPUThreadPriority。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先
/// - 後: 最後に受けた順、初めは 0 を書いて S_OK。出力先が NULL なら E_INVALIDARG @test(sake_d3d11_core::object::settings::tests::a_setting_is_kept_when_in_range) @test(sake::guests dxgiresource::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_thread_priority(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let value = lookup::device(view.objects, this.0)?.1.urgency.to_le_bytes();
    told(view, out, value, E_INVALIDARG)
}

/// IDXGIDevice::GetMaximumFrameLatency。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先
/// - 後: 最後に受けた数、初めは 3 を書いて S_OK。出力先が NULL なら DXGI_ERROR_INVALID_CALL @test(sake_d3d11_core::object::settings::tests::a_setting_is_kept_when_in_range) @test(sake::guests dxgiresource::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_frame_latency(view: Described<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let value = lookup::device(view.objects, this.0)?.1.latency.to_le_bytes();
    told(view, out, value, INVALID_CALL)
}

/// 番号 `id` の装置の状態。
fn device_at(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Device, Halt> {
    let Some(Kind::Device(device)) = objects.get_mut(id).map(|object| &mut object.kind) else {
        return Err(Halt::Refused(D3d11CoreCase::NotDevice.into()));
    };
    Ok(device)
}

/// 面 `this` の装置の状態。
fn this_device(objects: &mut Objects<Kind>, this: u32) -> Result<&mut Device, Halt> {
    let (id, _) = lookup::device(objects, this)?;
    device_at(objects, id)
}

/// ID3D11Device::SetExceptionMode。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 0 か 1 なら持って S_OK、他は何も変えず E_INVALIDARG @test(sake_d3d11_core::object::settings::tests::a_setting_is_kept_when_in_range) @test(sake::guests d3d11device::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_exception_mode(objects: &mut Objects<Kind>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    let device = this_device(objects, this.0)?;
    if flags.0 > 1 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    device.raise = flags.0;
    Ok(Answer::new(0))
}

/// IDXGIDevice::SetGPUThreadPriority。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: -7 から 7 なら持って S_OK、他は何も変えず E_INVALIDARG @test(sake_d3d11_core::object::settings::tests::a_setting_is_kept_when_in_range) @test(sake::guests dxgiresource::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_thread_priority(objects: &mut Objects<Kind>, (this, value): (ComObject, WorkOrder)) -> Result<Answer, Halt> {
    let device = this_device(objects, this.0)?;
    if !(-7..=7).contains(&value.0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    device.urgency = value.0;
    Ok(Answer::new(0))
}

/// IDXGIDevice::SetMaximumFrameLatency。
///
/// # 契約
/// - 拒む: 装置でない
/// - 後: 0 から 16 なら持って S_OK、他は何も変えず DXGI_ERROR_INVALID_CALL @test(sake_d3d11_core::object::settings::tests::a_setting_is_kept_when_in_range) @test(sake::guests dxgiresource::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_frame_latency(objects: &mut Objects<Kind>, (this, value): (ComObject, Number)) -> Result<Answer, Halt> {
    /// 受ける最も大きい数。
    const DEEPEST: u32 = 16;
    let device = this_device(objects, this.0)?;
    if value.0 > DEEPEST {
        return Ok(Answer::new(INVALID_CALL));
    }
    device.latency = value.0;
    Ok(Answer::new(0))
}

/// 面 `this` (装置かその子の面) の装置の番号。
fn locked(objects: &Objects<Kind>, this: u32) -> Result<Id, Halt> {
    let id = objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))
}

/// ID3D10Multithread::SetMultithreadProtected。
///
/// # 契約
/// - 拒む: 装置の下に無い面
/// - 後: 旗を決めて、前の旗を返す @test(sake_d3d11_core::object::settings::tests::the_protection_flag_returns_the_last_one) @test(sake::guests d3d10mt::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn set_protected(objects: &mut Objects<Kind>, (this, on): (ComObject, Number)) -> Result<Answer, Halt> {
    let id = locked(objects, this.0)?;
    let before = device_at(objects, id)?.protect(on.0 != 0);
    Ok(Answer::new(u32::from(before)))
}

/// ID3D10Multithread::GetMultithreadProtected。
///
/// # 契約
/// - 拒む: 装置の下に無い面
/// - 後: 今の旗 @test(sake_d3d11_core::object::settings::tests::the_protection_flag_returns_the_last_one) @test(sake::guests d3d10mt::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn get_protected(objects: &mut Objects<Kind>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let id = locked(objects, this.0)?;
    Ok(Answer::new(u32::from(device_at(objects, id)?.protected())))
}

#[cfg(test)]
mod tests;
