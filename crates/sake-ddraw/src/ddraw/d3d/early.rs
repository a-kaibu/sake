//! Direct3D 2・5・6 (IDirect3DDevice・2・3) の装置の、版だけの状態の読み書き。
//!
//! 装置の状態の大半は Direct3D 7 の装置と同じ形で持つ。Direct3D 2 の装置は面の QueryInterface で得る、面のもう一つのインターフェイスで、
//! 参照は面が数える (guest/d3d6make.golden)。

mod states;
pub(in crate::ddraw) use states::set_state;

use sake::end::End;
use sake::win::api::unsupported;

use super::{any_device7, any_device7_mut};
use crate::ddraw::Ddraw;
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::Early;

/// Direct3D 6 までの装置 `this` の、版だけの状態。
pub(in crate::ddraw) fn any_early<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Early, End> {
    any_device7(ddraw, api, this)?.early.as_ref().ok_or(unsupported(api, DdrawCase::OtherDirectDrawKind))
}

/// [`any_early`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Early, End>)]
pub(super) fn any_early_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Early, End> {
    any_device7_mut(ddraw, api, this)?.early.as_mut().ok_or(unsupported(api, DdrawCase::OtherDirectDrawKind))
}

