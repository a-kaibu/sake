//! dinput8 の関数の表 (`DirectInput8Create`) と、IDirectInput8・IDirectInputDevice8 の方法。
//!
//! 装置の取得の規則は [`super::device`]、参照の数とポインタは [`super::object`] にあり、ここはゲストのメモリと最後のエラーを扱う。

mod properties;
pub(crate) use self::properties::{shape, get_property, set_property};
mod buffered;
pub(crate) use self::buffered::{get_device_data, set_event_notification};
mod lookup;
use self::lookup::identity;
pub(crate) use self::lookup::{device, gear, edition, front, core_api, asked_size};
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
/// E_NOINTERFACE。
pub(crate) const E_NOINTERFACE: u32 = 0x8000_4002;
/// DIERR_DEVICENOTREG。
const DIERR_DEVICENOTREG: u32 = 0x8004_0154;
