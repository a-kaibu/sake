//! DirectInput のインターフェイスと装置の GUID (DirectX 9 SDK の dinput.h)。

use crate::object::{Edition, Face, Kind};
use sake_num::{guid, with_data1};
use sake_input_core::dinput::custom;
use sake_input_core::dinput::guids::{Instance, Named, named, system_device};

/// IID_IUnknown。
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IDirectInput8A。
const IID_INPUT_A: [u8; 16] = guid(0xBF798030_483A_4DA2_AA99_5D64ED369700);
/// IID_IDirectInput8W。
const IID_INPUT_W: [u8; 16] = guid(0xBF798031_483A_4DA2_AA99_5D64ED369700);
/// IID_IDirectInputDevice8A。
const IID_DEVICE_A: [u8; 16] = guid(0x54D41080_DC15_4833_A41B_748F73A38179);
/// IID_IDirectInputDevice8W。
const IID_DEVICE_W: [u8; 16] = guid(0x54D41081_DC15_4833_A41B_748F73A38179);
/// IID_IDirectInputA・IID_IDirectInput2A・IID_IDirectInput7A。
const CLASSIC_INPUT_A: [[u8; 16]; 3] = [old_input(0x8952_1360), old_input(0x5944_E662), newer_input(0x9A4C_B684)];
/// IID_IDirectInputW・IID_IDirectInput2W・IID_IDirectInput7W。
const CLASSIC_INPUT_W: [[u8; 16]; 3] = [old_input(0x8952_1361), old_input(0x5944_E663), newer_input(0x9A4C_B685)];
/// IID_IDirectInputDeviceA・IID_IDirectInputDevice2A・IID_IDirectInputDevice7A。
const CLASSIC_DEVICE_A: [[u8; 16]; 3] = [old_device(0x5944_E680), old_device(0x5944_E682), guid(0x57D7C6BC_2356_11D3_8E9D_00C04F6844AE)];
/// IID_IDirectInputDeviceW・IID_IDirectInputDevice2W・IID_IDirectInputDevice7W。
const CLASSIC_DEVICE_W: [[u8; 16]; 3] = [old_device(0x5944_E681), old_device(0x5944_E683), guid(0x57D7C6BD_2356_11D3_8E9D_00C04F6844AE)];

/// GUID_Joystick の最初の語。
const JOYSTICK: u32 = 0x6F1D_2B70;


/// 最初の語が `data1` の、IDirectInput・IDirectInput2 の IID。
const fn old_input(data1: u32) -> [u8; 16] {
    with_data1(guid(0x00000000_AA8A_11CF_BFC7_444553540000), data1)
}

/// 最初の語が `data1` の、IDirectInput7 の IID。
const fn newer_input(data1: u32) -> [u8; 16] {
    with_data1(guid(0x00000000_236D_11D3_8E9D_00C04F6844AE), data1)
}

/// 最初の語が `data1` の、IDirectInputDevice・IDirectInputDevice2 の IID。
const fn old_device(data1: u32) -> [u8; 16] {
    with_data1(guid(0x00000000_C92E_11CF_BFC7_444553540000), data1)
}

/// `kind` のオブジェクトへの照会 `iid` が求める面。
///
/// # 契約
/// - 拒む: そのオブジェクトの持たないインターフェイスなら `None`
/// - 後: IUnknown、A、W の面。dinput.dll の三つの版の IID は同じ面 @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_wanted_faces)
#[must_use]
pub fn wanted_face(kind: Kind, iid: [u8; 16]) -> Option<Face> {
    let (ansi, wide) = match kind {
        Kind::Input(Edition::Classic) => (CLASSIC_INPUT_A, CLASSIC_INPUT_W),
        Kind::Device(Edition::Classic, _, _) => (CLASSIC_DEVICE_A, CLASSIC_DEVICE_W),
        Kind::Input(Edition::Eight) => ([IID_INPUT_A; 3], [IID_INPUT_W; 3]),
        Kind::Device(Edition::Eight, _, _) => ([IID_DEVICE_A; 3], [IID_DEVICE_W; 3]),
    };
    if ansi.contains(&iid) {
        Some(Face::Ansi)
    } else if wide.contains(&iid) {
        Some(Face::Wide)
    } else if iid == IID_IUNKNOWN {
        Some(Face::Unknown)
    } else {
        None
    }
}

/// CreateDevice の求める装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceGuid {
    /// GUID_SysKeyboard とその別名。
    Keyboard(Instance),
    /// GUID_SysMouse とその別名。
    Mouse(Instance),
    /// システムのキーボードとマウスの他の、dinput.h の決まった装置 (GUID_Joystick)。
    OtherSystem,
    /// 登録の無い装置。
    Unknown,
}

/// 装置の GUID の種類。
///
/// # 契約
/// - 後: GUID_SysKeyboard・GUID_SysMouse とその別名は `Keyboard`・`Mouse`、GUID_Joystick は `OtherSystem`、他は `Unknown` @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputobjects::the_default_host_matches_windows) @kani(dinput_device_guids)
#[must_use]
pub fn device_of(wanted: [u8; 16]) -> DeviceGuid {
    let [a, b, c, d, ..] = wanted;
    let data1 = u32::from_le_bytes([a, b, c, d]);
    if wanted != system_device(data1) {
        return DeviceGuid::Unknown;
    }
    match named(data1) {
        Some(Named { gear: custom::Kind::Keyboard, instance }) => DeviceGuid::Keyboard(instance),
        Some(Named { gear: custom::Kind::Mouse, instance }) => DeviceGuid::Mouse(instance),
        None => {
            if data1 == JOYSTICK { DeviceGuid::OtherSystem } else { DeviceGuid::Unknown }
        }
    }
}
