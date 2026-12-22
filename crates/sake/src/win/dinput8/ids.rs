//! DirectInput のインターフェイスと装置の GUID (DirectX 9 SDK の dinput.h)。

use super::object::{Face, Kind};
use crate::win::ole32::com::{IID_IUNKNOWN, guid};

/// IID_IDirectInput8A。
const IID_INPUT_A: [u8; 16] = guid(0xBF79_8030, 0x483A, 0x4DA2, [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00]);
/// IID_IDirectInput8W。
const IID_INPUT_W: [u8; 16] = guid(0xBF79_8031, 0x483A, 0x4DA2, [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00]);
/// IID_IDirectInputDevice8A。
const IID_DEVICE_A: [u8; 16] = guid(0x54D4_1080, 0xDC15, 0x4833, [0xA4, 0x1B, 0x74, 0x8F, 0x73, 0xA3, 0x81, 0x79]);
/// IID_IDirectInputDevice8W。
const IID_DEVICE_W: [u8; 16] = guid(0x54D4_1081, 0xDC15, 0x4833, [0xA4, 0x1B, 0x74, 0x8F, 0x73, 0xA3, 0x81, 0x79]);
/// GUID_SysKeyboard の最初の語。
const KEYBOARD: u32 = 0x6F1D_2B61;
/// GUID_Key。
pub(super) const KEY: [u8; 16] = guid(0x5572_8220, 0xD33C, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00]);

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
/// - 後: IUnknown、A、W の面 @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_wanted_faces)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Kind, [u8; 16]) -> Option<Face>)]
pub(super) fn wanted_face(kind: Kind, iid: [u8; 16]) -> Option<Face> {
    let (ansi, wide) = match kind {
        Kind::Input => (IID_INPUT_A, IID_INPUT_W),
        Kind::Keyboard(_) => (IID_DEVICE_A, IID_DEVICE_W),
    };
    if iid == ansi {
        Some(Face::Ansi)
    } else if iid == wide {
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
    /// システムのキーボードの他の、dinput.h の決まった装置。
    OtherSystem,
    /// 登録の無い装置。
    Unknown,
}

/// 装置の GUID の種類。
///
/// # 契約
/// - 後: GUID_SysKeyboard は `Keyboard`、GUID_SysMouse・GUID_Joystick と SysMouseEm・SysKeyboardEm の四つは `OtherSystem`、他は `Unknown` @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_device_guids)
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
        // GUID_SysMouse、GUID_Joystick、GUID_SysMouseEm、GUID_SysMouseEm2、GUID_SysKeyboardEm、GUID_SysKeyboardEm2。
        0x6F1D_2B60 | 0x6F1D_2B70 | 0x6F1D_2B80..=0x6F1D_2B83 => DeviceGuid::OtherSystem,
        _ => DeviceGuid::Unknown,
    }
}
