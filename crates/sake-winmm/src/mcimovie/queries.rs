//! 開いた動画の装置への問い合わせと時間の単位の命令 (guest/mciset.golden)。答えの規則は [`sake_winmm_core::movie::query`]。

use sake::end::End;
use sake_winmm_core::mci::MciCase;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::Reply;
use sake_winmm_core::code::Code;
use sake_winmm_core::movie::motion::Motion;
use sake_winmm_core::movie::query::{Asked, Status, TimeFormat, asks_a_rectangle, capability, rectangle};

use crate::cases::WinmmCase;

use super::super::Winmm;
use super::super::mciparams;
use sake_winapi::portable::MciParamsAt;
use sake_winmm_core::mciparams::{CAPABILITY, RECTANGLE, SET, STATUS};
use super::commands::answered_at_once;
use super::*;

/// 最後のエラーを 0 にして、失敗の番号を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが `code` の番号 @test(sake::guests mciset::the_default_host_matches_windows)
fn refuse(ctx: &mut Ctx<'_, '_, Winmm>, code: Code) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(code.word()))
}

/// MCI_STATUS: 再生の状態・位置・長さ・単位と、装置の状態。
///
/// # 契約
/// - 拒む: 測っていない旗か項目は `Unsupported`
/// - 後: 項目の値を書いて、最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mciset::the_default_host_matches_windows)
pub(super) fn status(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: MciParamsAt) -> Result<Reply, End> {
    let [_, _, item, _] = mciparams::read::<4>(ctx, API, param, &STATUS)?;
    if flags != STATUS_ITEM {
        return Err(unsupported(API, MciCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let now = ctx.now();
    let player = commands::player(&mut ctx.dll_mut().movies)?;
    let status = Status { movie: &player.movie, motion: player.motion, at: player.motion.position(now), format: player.format };
    let value = status.item(item).ok_or(unsupported(API, MciCase::UnmeasuredMciFlags))?;
    mciparams::write(ctx, API, param, (&STATUS, 1), value)?;
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_SET: 時間の単位を変える。
///
/// # 契約
/// - 拒む: 測っていない旗と単位、再生中の指定、待っている知らせがあるときの MCI_NOTIFY は `Unsupported`
/// - 後: MCI_SET_TIME_FORMAT が無いか装置に無い単位なら MCIERR_UNSUPPORTED_FUNCTION、他は単位を変えて 0。MCI_NOTIFY なら直ちに知らせる @test(sake::guests mciset::the_default_host_matches_windows)
pub(super) fn set(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: MciParamsAt) -> Result<Reply, End> {
    if flags == 0 || flags == MCI_WAIT {
        return refuse(ctx, Code::UnsupportedFunction);
    }
    if flags & !(MCI_NOTIFY | MCI_WAIT) != SET_TIME_FORMAT || flags & (MCI_NOTIFY | MCI_WAIT) == MCI_NOTIFY | MCI_WAIT {
        return Err(unsupported(API, MciCase::UnmeasuredMciFlags));
    }
    let [callback, value] = mciparams::read::<2>(ctx, API, param, &SET)?;
    let format = match TimeFormat::of(value) {
        Asked::Answer(format) => format,
        Asked::Unsupported => return refuse(ctx, Code::UnsupportedFunction),
        Asked::Unmeasured => return Err(unsupported(API, MciCase::UnmeasuredMciFlags)),
    };
    advance(ctx)?;
    let player = commands::player(&mut ctx.dll_mut().movies)?;
    if matches!(player.motion, Motion::Playing { .. }) {
        return Err(unsupported(API, MciCase::UnmeasuredMciFlags));
    }
    if flags & MCI_NOTIFY != 0 && player.notify.is_some() {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciNotify));
    }
    player.format = format;
    answered_at_once(ctx, flags, callback)?;
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_GETDEVCAPS: 装置の能力。
///
/// # 契約
/// - 拒む: 測っていない旗か項目は `Unsupported`
/// - 後: 項目の値を書いて 0、装置に無い項目は MCIERR_UNSUPPORTED_FUNCTION @test(sake::guests mciset::the_default_host_matches_windows)
pub(super) fn capabilities(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: MciParamsAt) -> Result<Reply, End> {
    let [_, _, item] = mciparams::read::<3>(ctx, API, param, &CAPABILITY)?;
    if flags != STATUS_ITEM {
        return Err(unsupported(API, MciCase::UnmeasuredMciFlags));
    }
    let sound = commands::player(&mut ctx.dll_mut().movies)?.movie.sound().is_some();
    match capability(item, sound) {
        Asked::Answer(value) => {
            mciparams::write(ctx, API, param, (&CAPABILITY, 1), value)?;
            succeed(ctx, WinError::SUCCESS)
        }
        Asked::Unsupported => refuse(ctx, Code::UnsupportedFunction),
        Asked::Unmeasured => Err(unsupported(API, MciCase::UnmeasuredMciFlags)),
    }
}

/// MCI_WHERE: 映像の元の大きさか、映している長方形。
///
/// # 契約
/// - 拒む: 測っていない旗は `Unsupported`
/// - 後: 元と行き先はどちらも (0, 0, 幅, 高さ) を書いて 0、指定が無ければ MCIERR_MISSING_PARAMETER @test(sake::guests mciset::the_default_host_matches_windows)
pub(super) fn place(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: MciParamsAt) -> Result<Reply, End> {
    if flags == 0 {
        return refuse(ctx, Code::MissingParameter);
    }
    if !asks_a_rectangle(flags) {
        return Err(unsupported(API, MciCase::UnmeasuredMciFlags));
    }
    let size = commands::player(&mut ctx.dll_mut().movies)?.movie.size();
    let [left, top, right, bottom] = rectangle(size);
    for (index, value) in (1..).zip([left, top, right, bottom]) {
        mciparams::write(ctx, API, param, (&RECTANGLE, index), value)?;
    }
    succeed(ctx, WinError::SUCCESS)
}
