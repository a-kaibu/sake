//! dinput8 の関数の表 (`DirectInput8Create`) と、IDirectInput8・IDirectInputDevice8 の方法。
//!
//! 装置の取得の規則は [`super::device`]、参照の数とポインタは [`super::object`] にあり、ここはゲストのメモリと最後のエラーを扱う。

mod properties;
pub(crate) use self::properties::{shape, get_property, set_property};
mod buffered;
use self::buffered::{read_mouse, axes, listen};
pub(crate) use self::buffered::{get_device_data, set_event_notification};
mod reading;
use self::reading::moves;
pub(crate) use self::reading::{get_device_state, poll, gear_kind, asked_size, get_capabilities};
mod holding;
use self::holding::acquired;
pub(crate) use self::holding::{set_cooperative_level, acquire, unacquire};
mod layouts;
pub(crate) use self::layouts::{set_data_format};
mod lookup;
use self::lookup::{before, identity};
pub(crate) use self::lookup::{device, gear, edition, front, core_api};
mod creation;
pub(crate) use self::creation::{same_face, create_device, create_device_ex};
mod factory;
use self::factory::{requested, direct_input8_create};
pub(crate) use self::factory::{made, refused, requested_input, new_input, query_interface, add_ref, release};
use sake::win::api::{Api, api};


/// 緩衝していない装置の GetDeviceData の答え。
const DIERR_NOTBUFFERED: u32 = 0x8004_0207;
/// DIGDD_PEEK。
const DIGDD_PEEK: u32 = 1;
/// 実装している dinput8 の関数。
pub static APIS: [Api; 1] = [
    api!(Dinput8, "DirectInput8Create", direct_input8_create, loads Unmeasured),
];

/// E_POINTER。
pub(crate) const E_POINTER: u32 = 0x8000_4003;
/// HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW)。大きすぎる状態の形式の答え。
const ARITHMETIC_OVERFLOW: u32 = 0x8007_0216;
/// 受けることを確かめた一番大きい状態のバイト数と、桁あふれになると確かめた一番小さいバイト数 (guest/dinputformat.golden)。
const MEASURED_STATE: u32 = 0x1_0000;
const OVERFLOWING_STATE: u32 = 0x7FFF_FFFC;
/// E_NOINTERFACE。
pub(crate) const E_NOINTERFACE: u32 = 0x8000_4002;
/// DIERR_DEVICENOTREG。
const DIERR_DEVICENOTREG: u32 = 0x8004_0154;
