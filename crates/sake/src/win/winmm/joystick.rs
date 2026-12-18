//! ジョイスティック: joyGetNumDevs・joyGetPosEx・joyGetDevCapsA。
//!
//! ジョイスティックは一つもつながっていない (guest/joystick.golden の Windows 実機と同じ答え)。
//! SDL 1.2 の SDL_SYS_JoystickInit は番号ごとに joyGetPosEx を呼び、成功した番号だけ数える。

use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, api};
use crate::win::{Env, Reply, Windows, access_violation};

/// ジョイスティックの関数。
pub static APIS: [Api; 3] = [
    api!("winmm", "joyGetNumDevs", joy_get_num_devs),
    api!("winmm", "joyGetPosEx", joy_get_pos_ex),
    api!("winmm", "joyGetDevCapsA", joy_get_dev_caps_a),
];

/// ドライバの扱える番号の数。
const DEVICES: u32 = 16;
/// JOYERR_PARMS・MMSYSERR_NODRIVER。
const JOYERR_PARMS: u32 = 165;
const MMSYSERR_NODRIVER: u32 = 6;
/// JOYCAPSA の大きさ。
const JOYCAPS_SIZE: u32 = 404;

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
/// - 後: 何も書かず JOYERR_PARMS
/// - 変える: なし
/// - 失敗: 何も変えない
fn joy_get_pos_ex(_: &mut Windows, _: &mut Env<'_>, _: At, [_id, _info]: [u32; 2]) -> Result<Reply, End> {
    Ok(Reply::Return(JOYERR_PARMS))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 16 より小さい番号は、大きさが JOYCAPSA (404) なら JOYCAPSA を 0 で埋め、JOYERR_PARMS。他の番号は何も書かず MMSYSERR_NODRIVER。埋められなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn joy_get_dev_caps_a(win: &mut Windows, env: &mut Env<'_>, at: At, [id, caps, size]: [u32; 3]) -> Result<Reply, End> {
    if id >= DEVICES {
        return Ok(Reply::Return(MMSYSERR_NODRIVER));
    }
    if size == JOYCAPS_SIZE {
        let zeros = vec![0u8; crate::guest::host_len(JOYCAPS_SIZE)];
        if let Err(fault) = abi::write_bytes(win.core.process, env, Va::new(caps), &zeros).or_fault()? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(JOYERR_PARMS))
}
