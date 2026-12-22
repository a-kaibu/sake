//! DirectInput のインターフェイスと装置の GUID (DirectX 9 SDK の dinput.h)。

use super::object::{Edition, Face, Kind};
use crate::win::ole32::com::{IID_IUNKNOWN, guid};

/// IID_IDirectInput8A。
const IID_INPUT_A: [u8; 16] = guid(0xBF79_8030, 0x483A, 0x4DA2, [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00]);
/// IID_IDirectInput8W。
const IID_INPUT_W: [u8; 16] = guid(0xBF79_8031, 0x483A, 0x4DA2, [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00]);
/// IID_IDirectInputDevice8A。
const IID_DEVICE_A: [u8; 16] = guid(0x54D4_1080, 0xDC15, 0x4833, [0xA4, 0x1B, 0x74, 0x8F, 0x73, 0xA3, 0x81, 0x79]);
/// IID_IDirectInputDevice8W。
const IID_DEVICE_W: [u8; 16] = guid(0x54D4_1081, 0xDC15, 0x4833, [0xA4, 0x1B, 0x74, 0x8F, 0x73, 0xA3, 0x81, 0x79]);
/// IID_IDirectInputA・IID_IDirectInput2A・IID_IDirectInput7A。
const CLASSIC_INPUT_A: [[u8; 16]; 3] = [old_input(0x8952_1360), old_input(0x5944_E662), newer_input(0x9A4C_B684)];
/// IID_IDirectInputW・IID_IDirectInput2W・IID_IDirectInput7W。
const CLASSIC_INPUT_W: [[u8; 16]; 3] = [old_input(0x8952_1361), old_input(0x5944_E663), newer_input(0x9A4C_B685)];
/// IID_IDirectInputDeviceA・IID_IDirectInputDevice2A・IID_IDirectInputDevice7A。
const CLASSIC_DEVICE_A: [[u8; 16]; 3] = [old_device(0x5944_E680), old_device(0x5944_E682), guid(0x57D7_C6BC, 0x2356, 0x11D3, [0x8E, 0x9D, 0x00, 0xC0, 0x4F, 0x68, 0x44, 0xAE])];
/// IID_IDirectInputDeviceW・IID_IDirectInputDevice2W・IID_IDirectInputDevice7W。
const CLASSIC_DEVICE_W: [[u8; 16]; 3] = [old_device(0x5944_E681), old_device(0x5944_E683), guid(0x57D7_C6BD, 0x2356, 0x11D3, [0x8E, 0x9D, 0x00, 0xC0, 0x4F, 0x68, 0x44, 0xAE])];

/// GUID_SysKeyboard の最初の語。
const KEYBOARD: u32 = 0x6F1D_2B61;
/// GUID_SysMouse の最初の語。
const MOUSE: u32 = 0x6F1D_2B60;
/// GUID_Key。
pub(super) const KEY: [u8; 16] = guid(0x5572_8220, 0xD33C, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00]);

/// GUID_XAxis・GUID_YAxis・GUID_ZAxis。
pub(super) const AXES: [[u8; 16]; 3] = [axis(0xA36D_02E0), axis(0xA36D_02E1), axis(0xA36D_02E2)];

/// 最初の語が `data1` の、IDirectInput・IDirectInput2 の IID。
///
/// # 契約
/// - 後: `data1` の他は共通の IID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn old_input(data1: u32) -> [u8; 16] {
    guid(data1, 0xAA8A, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// 最初の語が `data1` の、IDirectInput7 の IID。
///
/// # 契約
/// - 後: `data1` の他は共通の IID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn newer_input(data1: u32) -> [u8; 16] {
    guid(data1, 0x236D, 0x11D3, [0x8E, 0x9D, 0x00, 0xC0, 0x4F, 0x68, 0x44, 0xAE])
}

/// 最初の語が `data1` の、IDirectInputDevice・IDirectInputDevice2 の IID。
///
/// # 契約
/// - 後: `data1` の他は共通の IID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn old_device(data1: u32) -> [u8; 16] {
    guid(data1, 0xC92E, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// 最初の語が `data1` の、軸の GUID。
///
/// # 契約
/// - 後: `data1` の他は軸に共通の GUID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn axis(data1: u32) -> [u8; 16] {
    guid(data1, 0xC9F3, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// 最初の語が `data1` の、dinput.h の決まった装置の GUID。
///
/// # 契約
/// - 後: `data1` の他は決まった装置に共通の GUID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn system_device(data1: u32) -> [u8; 16] {
    guid(data1, 0xD5A0, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// `kind` のオブジェクトへの照会 `iid` が求める面。
///
/// # 契約
/// - 拒む: そのオブジェクトの持たないインターフェイスなら `None`
/// - 後: IUnknown、A、W の面。dinput.dll の三つの版の IID は同じ面 @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_wanted_faces)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Kind, [u8; 16]) -> Option<Face>)]
pub(super) fn wanted_face(kind: Kind, iid: [u8; 16]) -> Option<Face> {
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
pub(super) enum DeviceGuid {
    /// GUID_SysKeyboard。
    Keyboard,
    /// GUID_SysMouse。
    Mouse,
    /// システムのキーボードとマウスの他の、dinput.h の決まった装置。
    OtherSystem,
    /// 登録の無い装置。
    Unknown,
}

/// 装置の GUID の種類。
///
/// # 契約
/// - 後: GUID_SysKeyboard は `Keyboard`、GUID_SysMouse は `Mouse`、GUID_Joystick と SysMouseEm・SysKeyboardEm の四つは `OtherSystem`、他は `Unknown` @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_device_guids)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u8; 16]) -> DeviceGuid)]
pub(super) fn device_of(wanted: [u8; 16]) -> DeviceGuid {
    let [a, b, c, d, ..] = wanted;
    let data1 = u32::from_le_bytes([a, b, c, d]);
    if wanted != system_device(data1) {
        return DeviceGuid::Unknown;
    }
    match data1 {
        KEYBOARD => DeviceGuid::Keyboard,
        MOUSE => DeviceGuid::Mouse,
        // GUID_Joystick、GUID_SysMouseEm、GUID_SysMouseEm2、GUID_SysKeyboardEm、GUID_SysKeyboardEm2。
        0x6F1D_2B70 | 0x6F1D_2B80..=0x6F1D_2B83 => DeviceGuid::OtherSystem,
        _ => DeviceGuid::Unknown,
    }
}
