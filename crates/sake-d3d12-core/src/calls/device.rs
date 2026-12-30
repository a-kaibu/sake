//! ID3D12Device の方法。

use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{DXGI_ERROR_DEVICE_RESET, S_OK, State};
use crate::device::increment;
use crate::object::Runtime;

/// ID3D12Device::GetNodeCount。
///
/// # 契約
/// - 後: 1 @test(sake::guests d3d12dev::the_default_host_matches_windows)
///
/// # Errors
/// 生きている装置のポインタでない。
pub fn get_node_count(runtime: &mut Runtime, (this,): (ComObject,)) -> Result<Answer, Halt> {
    runtime.as_device(this.0)?;
    Ok(Answer::new(1))
}

/// ID3D12Device::GetDescriptorHandleIncrementSize。
///
/// # 契約
/// - 後: [`increment`] @test(sake::guests d3d12dev::the_default_host_matches_windows)
///
/// # Errors
/// 生きている装置のポインタでない。
pub fn get_descriptor_handle_increment_size(runtime: &mut Runtime, (this, kind): (ComObject, ValueType)) -> Result<Answer, Halt> {
    runtime.as_device(this.0)?;
    Ok(Answer::new(increment(kind.0)))
}

/// ID3D12Device::GetDeviceRemovedReason。
///
/// # 契約
/// - 後: 実験の機能の切り替えで外れていれば DXGI_ERROR_DEVICE_RESET、他は S_OK @test(sake::guests d3d12rest::the_default_host_matches_windows)
///
/// # Errors
/// 生きている装置のポインタでない。
pub fn get_device_removed_reason(runtime: &mut Runtime, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let device = runtime.as_device(this.0)?;
    Ok(Answer::new(if device.removed { DXGI_ERROR_DEVICE_RESET } else { S_OK }))
}

/// ID3D12Device::GetAdapterLuid — 構造体を返す方法なので、呼び手が置き場所 `out` を渡す。
///
/// # 契約
/// - 後: 装置を作ったアダプターの LUID を書き、置き場所の番地を返す @test(sake::guests d3d12given::the_default_host_matches_windows)
///
/// # Errors
/// 生きている装置のポインタでない。置き場所に書けない。
pub fn get_adapter_luid(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let device = state.runtime.as_device(this.0)?;
    state.guest.write(out, &device.adapter.luid().bytes())?;
    Ok(Answer::new(out.get()))
}
