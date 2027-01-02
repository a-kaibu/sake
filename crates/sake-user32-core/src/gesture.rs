//! タッチ・ジェスチャー・ペン・画面の回転の関数を、触れる装置の無い機械で呼んだときの答え (user32)。
//!
//! Windows 実機 (guest/touchask.golden) で測った。触れる装置もペンも無いので、入力とジェスチャーのハンドルは
//! 一つも無く、ポインターの番号はどれも無い。装置の長方形は主な画面 (INVALID_HANDLE_VALUE) だけが答える。

pub mod config;
pub mod pointer;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::portable::{GestureInfoAt, TouchInputsAt};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};
use sake_core::end::Case;

use crate::ask::AskCase;
use crate::stray::Strays;
use crate::windows::Windows;

/// TOUCHINPUT の大きさ。
///
/// # 契約
/// - 後: 32 ビットは 40、x64 は 48 @test(sake::guests x64touchask::the_default_host_matches_windows)
const fn touch_input_size(width: Word) -> u32 {
    match width {
        Word::Narrow => 40,
        Word::Wide => 48,
    }
}

/// GESTUREINFO の大きさ。
///
/// # 契約
/// - 後: 32 ビットは 48、x64 は 56 @test(sake::guests x64touchask::the_default_host_matches_windows)
const fn gesture_info_size(width: Word) -> u32 {
    match width {
        Word::Narrow => 48,
        Word::Wide => 56,
    }
}
/// GESTURECONFIG の大きさ。
const CONFIG_SIZE: u32 = 12;
/// 回転の好みとして受ける値の上の端 (向きの 4 ビット)。
const ORIENTATIONS: u32 = 16;
/// AR_NOSENSOR。傾きの検出器の無い機械の回転の状態。
const NO_SENSOR: u32 = 0x10;
/// 主な画面を指すポインターの装置 (INVALID_HANDLE_VALUE)。
const PRIMARY_DEVICE: u32 = u32::MAX;

/// 画面の回転の好み (SetDisplayAutoRotationPreferences)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Rotation(u32);

impl Rotation {
    /// 好み `value` を受けたもの。向きの 4 ビットを超えるものは `None`。
    ///
    /// # 契約
    /// - 後: 16 未満だけが `Some` @test(only_four_orientation_bits_are_preferences)
    #[must_use]
    pub const fn preferred(value: u32) -> Option<Self> {
        if value < ORIENTATIONS { Some(Self(value)) } else { None }
    }

    /// 好みの値。
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 主な画面の幅と高さ (画素)。
    pub screen: sake_geom::Size<i32>,
    /// 回転の好み。
    pub rotation: &'a mut Rotation,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

const fn invalid() -> Answer {
    Answer::fail(WinError::INVALID_PARAMETER, FALSE)
}

/// 引数の番地を読み書きする番地にする。
///
/// # 契約
/// - 拒む: 4 GiB から先の番地は `Halt`
/// - 後: 同じ数値の番地 @test(a_preference_is_read_back)
pub(crate) fn near(ptr: Ptr) -> Result<Va, Halt> {
    ptr.near().ok_or(Halt::Refused(Case::from(AskCase::FarPointer)))
}

/// 閉じるハンドルが一つも無いときの CloseTouchInputHandle と CloseGestureInfoHandle。
///
/// # 契約
/// - 後: NULL は最後のエラーを変えずに FALSE、他は ERROR_INVALID_HANDLE で FALSE @test(no_handle_is_open)
pub const fn close_input_handle((): (), (handle,): (Handle,)) -> Result<Answer, Halt> {
    if handle.0 == 0 { Ok(Answer::new(FALSE)) } else { Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) }
}

/// GetTouchInputInfo。
///
/// # 契約
/// - 後: 大きさが TOUCHINPUT の大きさでないか、数が 0 か、入れ物が NULL なら ERROR_INVALID_PARAMETER、他は ERROR_INVALID_HANDLE で FALSE @test(no_handle_is_open) @test(sake::guests touchask::the_default_host_matches_windows)
pub const fn get_touch_input_info((): (), (_handle, count, inputs, size): (Handle, Number, TouchInputsAt, Number)) -> Result<Answer, Halt> {
    if size.0 != touch_input_size(inputs.width()) || count.0 == 0 || inputs.at().get() == 0 {
        Ok(invalid())
    } else {
        Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE))
    }
}

/// GetGestureInfo。
///
/// # 契約
/// - 拒む: 読めない番地は `Halt`
/// - 後: NULL か大きさの欄が GESTUREINFO の大きさでないものは ERROR_INVALID_PARAMETER、他は ERROR_INVALID_HANDLE で FALSE @test(no_handle_is_open) @test(sake::guests touchask::the_default_host_matches_windows)
pub fn get_gesture_info(mut guest: Guest<'_>, (_handle, info): (Handle, GestureInfoAt)) -> Result<Answer, Halt> {
    if info.at().get() == 0 || guest.words::<1>(info.at())? != [gesture_info_size(info.width())] {
        return Ok(invalid());
    }
    Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE))
}

/// GetPointerDeviceRects。
///
/// # 契約
/// - 拒む: 書けない番地は `Halt`
/// - 後: INVALID_HANDLE_VALUE と二つの入れ物は、画面の HIMETRIC (96 DPI) と画素の長方形を書いて TRUE。他は ERROR_INVALID_PARAMETER で FALSE (何も書かない) @test(only_the_primary_device_has_rects) @test(sake::guests touchask::the_default_host_matches_windows)
pub fn get_pointer_device_rects(mut view: View<'_>, (device, himetric, pixels): (Handle, Ptr, Ptr)) -> Result<Answer, Halt> {
    if device.0 != PRIMARY_DEVICE || himetric == Ptr::new(0) || pixels == Ptr::new(0) {
        return Ok(invalid());
    }
    let sake_geom::Size { width, height } = view.screen;
    view.guest.write(near(himetric)?, &rect_bytes(himetric_of(width), himetric_of(height)))?;
    view.guest.write(near(pixels)?, &rect_bytes(width, height))?;
    Ok(Answer::new(TRUE))
}

/// 画素の長さの HIMETRIC (1/100 mm) の長さ (96 DPI、切り捨て)。
///
/// # 契約
/// - 後: 0 以上の長さは減らない @test(only_the_primary_device_has_rects)
#[must_use]
pub const fn himetric_of(pixels: i32) -> i32 {
    pixels.saturating_mul(2540) / 96
}

/// 原点から幅 `right`、高さ `bottom` の RECT のバイト列。
const fn rect_bytes(right: i32, bottom: i32) -> [u8; 16] {
    let mut bytes = [0; 16];
    let (_, tail) = bytes.split_at_mut(8);
    let (wide, high) = tail.split_at_mut(4);
    wide.copy_from_slice(&right.to_le_bytes());
    high.copy_from_slice(&bottom.to_le_bytes());
    bytes
}

/// GetDisplayAutoRotationPreferences。
///
/// # 契約
/// - 拒む: 書けない番地は `Halt`
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE、他は今の好みを書いて TRUE @test(a_preference_is_read_back) @test(sake::guests touchask::the_default_host_matches_windows)
pub fn get_rotation_preferences(mut view: View<'_>, (out,): (Ptr,)) -> Result<Answer, Halt> {
    if out == Ptr::new(0) {
        return Ok(invalid());
    }
    view.guest.write(near(out)?, &view.rotation.bits().to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// SetDisplayAutoRotationPreferences。
///
/// # 契約
/// - 後: 16 以上は ERROR_INVALID_PARAMETER で FALSE (好みは変えない)、他は覚えて TRUE @test(a_preference_is_read_back)
pub const fn set_rotation_preferences(view: View<'_>, (value,): (Number,)) -> Result<Answer, Halt> {
    let Some(rotation) = Rotation::preferred(value.0) else { return Ok(invalid()) };
    *view.rotation = rotation;
    Ok(Answer::new(TRUE))
}

/// GetAutoRotationState。
///
/// # 契約
/// - 拒む: 書けない番地は `Halt`
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE、他は AR_NOSENSOR を書いて TRUE @test(sake::guests touchask::the_default_host_matches_windows)
pub fn get_auto_rotation_state(mut guest: Guest<'_>, (out,): (Ptr,)) -> Result<Answer, Halt> {
    if out == Ptr::new(0) {
        return Ok(invalid());
    }
    guest.write(near(out)?, &NO_SENSOR.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
