//! ジョイスティック: joyGetNumDevs・joyGetPosEx・joyGetDevCapsA。
//!
//! ジョイスティックは一つもつながっていない (guest/joystick.golden の Windows 実機と同じ答え)。
//! SDL 1.2 の SDL_SYS_JoystickInit は番号ごとに joyGetPosEx を呼び、成功した番号だけ数える。

use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::{Reply, access_violation};

use super::Winmm;

/// ジョイスティックの関数。
pub static APIS: [Api; 3] = [
    api!(Winmm, "joyGetNumDevs", joy_get_num_devs),
    api!(Winmm, "joyGetPosEx", joy_get_pos_ex, loads Joystick),
    api!(Winmm, "joyGetDevCapsA", joy_get_dev_caps_a, loads Unmeasured),
];

/// ドライバの扱える番号の数。
const DEVICES: u32 = 16;
/// JOYERR_PARMS・MMSYSERR_NODRIVER。
const JOYERR_PARMS: u32 = 165;
const MMSYSERR_NODRIVER: u32 = 6;
/// JOYCAPSA の大きさ。
const JOYCAPS_SIZE: u32 = 404;

/// # 契約
/// - 拒む: なし
/// - 後: ドライバの扱える番号の数 16
/// - 変える: なし
/// - 失敗: 何も変えない
const fn joy_get_num_devs(_: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(DEVICES))
}

/// # 契約
/// - 拒む: なし
/// - 後: 何も書かず JOYERR_PARMS
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va)) -> Result<Reply, End>)]
const fn joy_get_pos_ex(_: &mut Ctx<'_, '_, Winmm>, (_id, _info): (u32, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(JOYERR_PARMS))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 16 より小さい番号は、大きさが JOYCAPSA (404) なら JOYCAPSA を 0 で埋め、JOYERR_PARMS。他の番号は何も書かず MMSYSERR_NODRIVER。埋められなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, Va, u32)) -> Result<Reply, End>)]
fn joy_get_dev_caps_a(ctx: &mut Ctx<'_, '_, Winmm>, (id, caps, size): (u32, Va, u32)) -> Result<Reply, End> {
    if id >= DEVICES {
        return Ok(Reply::Return(MMSYSERR_NODRIVER));
    }
    if size == JOYCAPS_SIZE {
        let eip = ctx.at().eip;
        let (_, core, env) = ctx.parts();
        let zeros = vec![0u8; crate::guest::host_len(JOYCAPS_SIZE)];
        if let Err(fault) = abi::write_bytes(core.process, env, caps, &zeros).or_fault()? {
            return Ok(Reply::Raise(access_violation(eip, fault)));
        }
    }
    Ok(Reply::Return(JOYERR_PARMS))
}
