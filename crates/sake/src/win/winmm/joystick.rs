//! ジョイスティック: joyGetNumDevs・joyGetPosEx・joyGetDevCapsA。
//!
//! ジョイスティックは一つもつながっていない (guest/joystick.golden の Windows 実機と同じ答え)。
//! SDL 1.2 の SDL_SYS_JoystickInit は番号ごとに joyGetPosEx を呼び、成功した番号だけ数える。

use crate::end::End;
use crate::win::api::{Api, At, api};
use crate::win::{Env, Reply, Windows};

/// ジョイスティックの関数。
pub static APIS: [Api; 3] = [
    api!("winmm", "joyGetNumDevs", joy_get_num_devs, 0),
    api!("winmm", "joyGetPosEx", joy_get_pos_ex, 2),
    api!("winmm", "joyGetDevCapsA", joy_get_dev_caps_a, 3),
];

/// ドライバの扱える番号の数。
const DEVICES: u32 = 16;
/// JOYERR_PARMS・JOYERR_UNPLUGGED。
const JOYERR_PARMS: u32 = 165;
const JOYERR_UNPLUGGED: u32 = 167;

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ドライバの扱える番号の数 16
/// - 変える: なし
/// - 失敗: 何も変えない
fn joy_get_num_devs(_: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(DEVICES))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 何も書かず、16 より小さい番号は JOYERR_UNPLUGGED、他は JOYERR_PARMS
/// - 変える: なし
/// - 失敗: 何も変えない
fn joy_get_pos_ex(_: &mut Windows, _: &mut Env<'_>, _: At, [id, _info]: [u32; 2]) -> Result<Reply, End> {
    Ok(Reply::Return(if id < DEVICES { JOYERR_UNPLUGGED } else { JOYERR_PARMS }))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 何も書かず JOYERR_PARMS
/// - 変える: なし
/// - 失敗: 何も変えない
fn joy_get_dev_caps_a(_: &mut Windows, _: &mut Env<'_>, _: At, [_id, _caps, _size]: [u32; 3]) -> Result<Reply, End> {
    Ok(Reply::Return(JOYERR_PARMS))
}
