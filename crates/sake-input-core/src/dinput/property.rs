//! 装置のプロパティ (DIPROP_BUFFERSIZE・DIPROP_AXISMODE) の引数の確かめ方。
//!
//! Windows 実機の値は guest/dinputdata.golden。

use super::custom::Kind;
use super::layout::Axis;
use super::queue::{Shape, Source};

/// 引数の誤り (E_INVALIDARG)。
pub const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
/// 指したオブジェクトが無い (ERROR_FILE_NOT_FOUND の HRESULT)。
pub const DIERR_OBJECTNOTFOUND: u32 = 0x8007_0002;
/// そのプロパティは指せない (E_NOTIMPL)。
pub const DIERR_UNSUPPORTED: u32 = 0x8000_4001;
/// DIPROPHEADER の大きさ。
const HEADER_SIZE: u32 = 16;
/// DIPROPDWORD の大きさ。
const DWORD_SIZE: u32 = 20;
/// DIPH_DEVICE・DIPH_BYOFFSET・DIPH_BYID・DIPH_BYUSAGE。
const BY_DEVICE: u32 = 0;
const BY_OFFSET: u32 = 1;
const BY_ID: u32 = 2;
const BY_USAGE: u32 = 3;
/// マウスの軸とボタンの数 (GetCapabilities と同じ)。
const MOUSE_AXES: u32 = 3;
const MOUSE_BUTTONS: u32 = 5;
/// DIDFT_RELAXIS と DIDFT_PSHBUTTON。
const AXIS_TYPE: u32 = 0x01;
const BUTTON_TYPE: u32 = 0x04;

/// システムのキーボードのキー (DIK_*)。
pub const KEYS: [u8; 128] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10,
    0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20,
    0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30,
    0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x53, 0x56, 0x57, 0x58, 0x73, 0x7E, 0x90, 0x99, 0x9C, 0x9D, 0xA0, 0xA1, 0xA2, 0xA4,
    0xAE, 0xB0, 0xB2, 0xB5, 0xB7, 0xB8, 0xC5, 0xC7, 0xC8, 0xC9, 0xCB, 0xCD, 0xCF, 0xD0, 0xD1, 0xD2,
    0xD3, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xE3, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED,
];

/// DIPROPHEADER の後ろの三つの語と dwSize。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// dwSize。
    pub size: u32,
    /// dwHeaderSize。
    pub header_size: u32,
    /// dwObj。
    pub object: u32,
    /// dwHow。
    pub how: u32,
}

/// 確かめた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// 装置全体を指している。
    Device,
    /// 失敗の値。
    Fail(u32),
    /// Windows で測っていない。
    Unmeasured,
}

/// id (DIDFT_* | 番号 << 8) のオブジェクトがあるか。
fn has_id(gear: Kind, id: u32) -> bool {
    let (kind, instance) = (id & 0xFF, id >> 8);
    match gear {
        Kind::Mouse => (kind == AXIS_TYPE && instance < MOUSE_AXES) || (kind == BUTTON_TYPE && (MOUSE_AXES..MOUSE_AXES + MOUSE_BUTTONS).contains(&instance)),
        Kind::Keyboard => kind == BUTTON_TYPE && KEYS.iter().any(|&key| u32::from(key) == instance),
    }
}

/// 据えた形式 `shape` の `offset` にオブジェクトがあるか (形式を据えていなければ無い)。
fn has_offset(gear: Kind, shape: Option<Shape>, offset: u32) -> bool {
    let Some(shape) = shape else { return false };
    let found = |source| shape.offset(source) == Some(offset);
    match gear {
        Kind::Mouse => [Axis::X, Axis::Y, Axis::Wheel].into_iter().any(|axis| found(Source::Axis(axis))) || (0..5).any(|button| found(Source::Button(button))),
        Kind::Keyboard => KEYS.iter().any(|&key| found(Source::Key(key))),
    }
}

/// 装置全体のプロパティ (DIPROPDWORD) を指す引数かを確かめる。
///
/// # 契約
/// - 後: dwHeaderSize が 16 でなければ DIERR_INVALIDPARAM。DIPH_DEVICE は dwObj が 0 でなければ同じ。DIPH_BYOFFSET と DIPH_BYID は指すオブジェクトが無ければ DIERR_OBJECTNOTFOUND。dwSize が 20 でなければ DIERR_INVALIDPARAM。オブジェクトと DIPH_BYUSAGE は E_NOTIMPL @test(only_the_device_passes) @test(sake::guests dinputdata::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[must_use]
pub fn check(gear: Kind, shape: Option<Shape>, header: Header) -> Check {
    if header.header_size != HEADER_SIZE {
        return Check::Fail(DIERR_INVALIDPARAM);
    }
    match header.how {
        BY_DEVICE if header.object != 0 => return Check::Fail(DIERR_INVALIDPARAM),
        BY_OFFSET if !has_offset(gear, shape, header.object) => return Check::Fail(DIERR_OBJECTNOTFOUND),
        BY_ID if !has_id(gear, header.object) => return Check::Fail(DIERR_OBJECTNOTFOUND),
        BY_DEVICE | BY_OFFSET | BY_ID | BY_USAGE => {}
        _ => return Check::Unmeasured,
    }
    if header.size != DWORD_SIZE {
        return Check::Fail(DIERR_INVALIDPARAM);
    }
    if header.how == BY_DEVICE { Check::Device } else { Check::Fail(DIERR_UNSUPPORTED) }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Check, Header, check};
    use crate::dinput::custom::Kind;
    use crate::dinput::layout::Layout;
    use crate::dinput::queue::Shape;

    proptest! {
        /// 装置全体と答えるのは、DIPH_DEVICE の正しい大きさの引数だけ。
        #[test]
        fn only_the_device_passes(size in 0_u32..32, header_size in 0_u32..32, object in any::<u32>(), how in 0_u32..6, keyboard: bool) {
            let gear = if keyboard { Kind::Keyboard } else { Kind::Mouse };
            let layout = if keyboard { Layout::Keyboard } else { Layout::Mouse };
            let answer = check(gear, Some(Shape::new(layout, None)), Header { size, header_size, object, how });
            prop_assert_eq!(answer == Check::Device, size == 20 && header_size == 16 && how == 0 && object == 0);
        }
    }
}
