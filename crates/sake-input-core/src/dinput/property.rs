//! 装置のプロパティ (DIPROP_BUFFERSIZE・DIPROP_AXISMODE) の引数の確かめ方。
//!
//! Windows 実機の値は guest/dinputdata.golden。

use super::custom::Kind;
use super::layout::Axis;
use super::objects::KEYBOARD;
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
        Kind::Keyboard => kind == BUTTON_TYPE && KEYBOARD.iter().any(|key| u32::from(key.dik) == instance),
    }
}

/// 据えた形式 `shape` の `offset` にオブジェクトがあるか (形式を据えていなければ無い)。
fn has_offset(gear: Kind, shape: Option<Shape>, offset: u32) -> bool {
    let Some(shape) = shape else { return false };
    let found = |source| shape.offset(source) == Some(offset);
    match gear {
        Kind::Mouse => [Axis::X, Axis::Y, Axis::Wheel].into_iter().any(|axis| found(Source::Axis(axis))) || (0..5).any(|button| found(Source::Button(button))),
        Kind::Keyboard => KEYBOARD.iter().any(|key| found(Source::Key(key.dik))),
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
