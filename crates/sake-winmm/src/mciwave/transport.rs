//! 開いた装置の再生・停止・移動・状態の答え。装置の進み方は [`sake_winmm_core::wave::transport`]。

use kome::{Instant, SignalOp};
use sake::end::End;
use sake_winmm_core::mci::MciCase;
use sake::host::Output;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake_winmm_core::wave::status::{self as wave_status, Info, Status};
use sake_winmm_core::effect::{Effect, Effects};
use sake_winmm_core::wave::transport::Playing;
use sake_winmm_core::unit::Unit;
use super::super::Winmm;
use sake_winmm_core::code::Code;
use super::super::mcimovie::{self, MM_MCINOTIFY};
use super::super::needs;
use sake_winmm_core::words::{Goal, Reach, Track};
use super::*;

/// 装置の操作の後にすることを順にする。
///
/// # 契約
/// - 拒む: 印を立てられないか、知らせを積めないか、スレッドを起こせなければ `End`
/// - 後: 音の知らせ、待つ印、ウィンドウへの知らせ、スレッドの目覚ましを並びの順にする @test(sake::guests mciwave::the_default_host_matches_windows)
pub(in super::super) fn apply(ctx: &mut Ctx<'_, '_, Winmm>, Effects(effects): Effects) -> Result<(), End> {
    for effect in effects {
        match effect {
            Effect::Sound(sound) => ctx.env().outputs.push(Output::Sound(sound)),
            Effect::Ended(ended) => {
                let process = ctx.process();
                ctx.env().kernel.signal(process, ended, SignalOp::Set(1))?;
            }
            Effect::Notify { target, notice, id } => needs::post_to_window(ctx, target, MM_MCINOTIFY, notice.word(), id)?,
            Effect::Picture { screen, picture } => needs::show_picture(ctx, screen, &picture)?,
            Effect::Wake => mcimovie::wake(ctx)?,
        }
    }
    Ok(())
}

/// 番号 `id` の装置に `act` をして、後にすることをする。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`、[`apply`] の拒むもの
/// - 後: `act` の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn operate<T>(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, act: impl FnOnce(Playing<'_>, Instant, &mut Effects) -> T) -> Result<T, End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    let answer = act(Playing { id, deck: deck(ctx, id)? }, now, &mut effects);
    apply(ctx, effects)?;
    Ok(answer)
}

/// 番号 `id` の装置を鳴らす。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`Playing::play`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub fn play(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, reach: Reach, notify: Option<Hwnd>) -> Result<Result<(), Code>, End> {
    operate(ctx, id, |mut playing, now, effects| playing.play(reach, notify, now, effects))
}

/// 番号 `id` の装置を今の所で止める。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`Playing::stop`] のとおり @test(sake::guests mciwave::the_default_host_matches_windows)
pub fn stop(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, notify: Option<Hwnd>) -> Result<(), End> {
    operate(ctx, id, |mut playing, now, effects| playing.stop(notify, now, effects))
}

/// 番号 `id` の装置を一時停止する。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`Playing::pause`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub fn pause(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Result<(), Code>, End> {
    operate(ctx, id, |mut playing, now, effects| playing.pause(now, effects))
}

/// 番号 `id` の装置の一時停止を解く。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`Playing::resume`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub fn resume(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Result<(), Code>, End> {
    operate(ctx, id, |mut playing, now, effects| playing.resume(now, effects))
}

/// 番号 `id` の装置の位置を変える。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`Playing::seek`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub fn seek(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, goal: Goal) -> Result<Result<(), Code>, End> {
    operate(ctx, id, |mut playing, now, effects| playing.seek(goal, now, effects))
}

/// 番号 `id` の装置の時の単位を変える。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 時の単位が `unit` @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 装置が無ければ何も書かない
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Unit) -> Result<(), End>)]
pub fn set_unit(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, unit: Unit) -> Result<(), End> {
    deck(ctx, id)?.unit = unit;
    Ok(())
}

/// 番号 `id` の装置の状態の項目 `item` (MCI_STATUS_* の番号) の値。
///
/// # 契約
/// - 拒む: ファイルの無い装置の、長さの他の項目と、長さの他のトラックの値 (測っていない) は `Unsupported`
/// - 後: 項目の値。トラックは 1 だけで、他は MCIERR_OUTOFRANGE。録音の装置の番号は MCIERR_WAVE_INPUTSUNSUITABLE、装置に無い項目は MCIERR_UNSUPPORTED_FUNCTION @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 今まで進めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32, Track) -> Result<Result<u32, Code>, End>)]
pub(crate) fn status(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, item: u32, track: Track) -> Result<Result<u32, Code>, End> {
    let at = operate(ctx, id, |mut playing, now, effects| {
        playing.advance(now, effects);
        playing.position(now)
    })?;
    let deck = deck(ctx, id)?;
    let Some(Media { clip, .. }) = &deck.media else {
        return if item == wave_status::STATUS_LENGTH { Ok(Err(Code::UnsupportedFunction)) } else { Err(unsupported(api, WinmmCase::EmptyWaveDevice)) };
    };
    match wave_status::status(item, track, Info { unit: deck.unit, clip, at, travel: deck.travel }) {
        Status::Value(value) => Ok(Ok(value)),
        Status::Fail(code) => Ok(Err(code)),
        Status::Unmeasured => Err(unsupported(api, MciCase::UnmeasuredMciFlags)),
    }
}
