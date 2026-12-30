//! ジョイスティック: joyGetNumDevs・joyGetPosEx・joyGetDevCapsA。
//!
//! ジョイスティックは一つもつながっていない (guest/joystick.golden の Windows 実機と同じ答え)。
//! SDL 1.2 の SDL_SYS_JoystickInit は番号ごとに joyGetPosEx を呼び、成功した番号だけ数える。

use sake_winapi::args::{DataLength, DeviceNumber};
use sake_winapi::portable::SizeT;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

#[cfg(test)]
mod tests;

/// ドライバの扱える番号の数。
const DEVICES: u32 = 16;
/// JOYERR_PARMS・MMSYSERR_NODRIVER。
const JOYERR_PARMS: u32 = 165;
const MMSYSERR_NODRIVER: u32 = 6;
/// JOYCAPSA の大きさ。
const JOYCAPS_SIZE: u32 = 404;

/// ドライバの扱える番号の数 16。
///
/// # 契約
/// - 後: 16 @test(prop_no_joystick_is_connected) @test(sake::guests joystick::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn joy_get_num_devs((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(DEVICES))
}

/// 何も書かず JOYERR_PARMS。
///
/// # 契約
/// - 後: JOYERR_PARMS @test(prop_no_joystick_is_connected) @test(sake::guests joystick::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn joy_get_pos_ex((): (), (_id, _info): (DeviceNumber, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(JOYERR_PARMS))
}

/// joyGetDevCapsA。
///
/// # 契約
/// - 後: 16 より小さい番号は、大きさが JOYCAPSA (404) なら JOYCAPSA を 0 で埋め、JOYERR_PARMS。他の番号は何も書かず MMSYSERR_NODRIVER @test(prop_no_joystick_is_connected) @test(sake::guests joystick::the_default_host_matches_windows)
///
/// # Errors
///
/// 埋められなければ [`Halt::Fault`]。
pub fn joy_get_dev_caps_a(mut guest: Guest<'_>, (id, caps, size): (SizeT, Va, DataLength)) -> Result<Answer, Halt> {
    if id.0 >= u64::from(DEVICES) {
        return Ok(Answer::new(MMSYSERR_NODRIVER));
    }
    if size.0 == JOYCAPS_SIZE {
        guest.write(caps, &[0; 404])?;
    }
    Ok(Answer::new(JOYERR_PARMS))
}
