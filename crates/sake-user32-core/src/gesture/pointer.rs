//! 番号や装置を受けるポインターの関数の、触れる装置もペンも無い機械での答え (guest/touchask.golden)。
//! どの番号のポインターも無いので、受け取り先には何も書かない。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::guest::Ptr;
use sake_winapi::word::FALSE;

use super::invalid;

/// 番号のポインターが一つも無いときの、番号と入れ物を受ける関数 (GetPointerPenInfo など)。
///
/// # 契約
/// - 後: ERROR_INVALID_PARAMETER で FALSE @test(no_pointer_is_found)
pub const fn no_pointer_2((): (), _: (Number, Ptr)) -> Result<Answer, Halt> {
    Ok(invalid())
}

/// 引数が 3 つの [`no_pointer_2`]。
///
/// # 契約
/// - 後: [`no_pointer_2`] と同じ @test(no_pointer_is_found)
pub const fn no_pointer_3((): (), _: (Number, Ptr, Ptr)) -> Result<Answer, Halt> {
    Ok(invalid())
}

/// 引数が 4 つの [`no_pointer_2`]。
///
/// # 契約
/// - 後: [`no_pointer_2`] と同じ @test(no_pointer_is_found)
pub const fn no_pointer_4((): (), _: (Number, Ptr, Ptr, Ptr)) -> Result<Answer, Halt> {
    Ok(invalid())
}

/// GetPointerInputTransform。
///
/// # 契約
/// - 後: [`no_pointer_2`] と同じ @test(no_pointer_is_found)
pub const fn get_pointer_input_transform((): (), _: (Number, Number, Ptr)) -> Result<Answer, Halt> {
    Ok(invalid())
}

/// GetRawPointerDeviceData。
///
/// # 契約
/// - 後: [`no_pointer_2`] と同じ @test(no_pointer_is_found)
pub const fn get_raw_pointer_device_data((): (), _: (Number, Number, Number, Ptr, Ptr)) -> Result<Answer, Halt> {
    Ok(invalid())
}

/// GetPointerTouchpadInfo。タッチパッドの無い機械は扱わないと答える。
///
/// # 契約
/// - 後: ERROR_NOT_SUPPORTED で FALSE @test(no_pointer_is_found)
pub const fn no_touchpad_2((): (), _: (Number, Ptr)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::NOT_SUPPORTED, FALSE))
}

/// GetPointerTouchpadInfoHistory。
///
/// # 契約
/// - 後: [`no_touchpad_2`] と同じ @test(no_pointer_is_found)
pub const fn no_touchpad_3((): (), _: (Number, Ptr, Ptr)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::NOT_SUPPORTED, FALSE))
}

/// SkipPointerFrameMessages。番号 0 は引数の誤り、他の番号は呼んだ側に手が出せない。
///
/// # 契約
/// - 後: 0 は ERROR_INVALID_PARAMETER、他は ERROR_ACCESS_DENIED で FALSE @test(skipping_asks_for_a_pointer_id) @test(sake::guests touchask::the_default_host_matches_windows)
pub const fn skip_pointer_frame_messages((): (), (id,): (Number,)) -> Result<Answer, Halt> {
    if id.0 == 0 { Ok(invalid()) } else { Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE)) }
}

/// GetPointerDeviceProperties。装置が一つも無い。
///
/// # 契約
/// - 後: 数の受け取り先か装置が NULL なら ERROR_INVALID_PARAMETER、他は ERROR_INVALID_HANDLE で FALSE @test(properties_need_a_device_and_a_count) @test(sake::guests touchask::the_default_host_matches_windows)
pub fn get_pointer_device_properties((): (), (device, count, _properties): (Handle, Ptr, Ptr)) -> Result<Answer, Halt> {
    if matches!(count.near(), Some(at) if at.get() == 0) || device.0 == 0 {
        Ok(invalid())
    } else {
        Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE))
    }
}
