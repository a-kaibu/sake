//! 開いた装置の再生・停止・移動・状態の答え。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::host::{Output, Sound};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake::win::state;
use sake_winmm_core::wave::play::Resumed;
use sake_winmm_core::wave::status::{self as wave_status, Info, Status};
use sake_winmm_core::unit::Unit;
use super::super::Winmm;
use sake_winmm_core::code::Code;
use super::super::mcimovie::{self, Notice};
use sake_winmm_core::words::{Goal, Reach, Track};
use super::*;

/// 今の再生を `at` で終わらせる: 待っている知らせを中断として届け、終わりを待つスレッドを起こす。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 装置は `at` で止まり、音の流れも待っている知らせも無い @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<(), End>)]
pub(super) fn halt(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, at: u32) -> Result<(), End> {
    let deck = deck(ctx, id)?;
    let mut player = deck.player();
    player.halt(at);
    deck.keep(player);
    let waiting = deck.notify.take();
    quiet(ctx, id)?;
    finish_waits(ctx, id)?;
    waiting.into_iter().try_for_each(|target| tell(ctx, id, target, Notice::Aborted))
}

/// 番号 `id` の装置の今の位置。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 位置のバイト (ファイルの無い装置は 0) @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn position(ctx: &Ctx<'_, '_, Winmm>, id: u32) -> Result<u32, End> {
    let now = ctx.now();
    let deck = ctx.dll().decks.decks.get(&id).ok_or(state("WAVE の装置が無い"))?;
    Ok(deck.media.as_ref().map(|media| deck.player().position(media.clip.pcm, now)).absent(Absent::Windows("mciwave"), 0))
}

/// 番号 `id` の装置を鳴らす。
///
/// # 契約
/// - 拒む: 資源を作れなければ `Limit`、知らせを積めなければ `End`
/// - 後: 範囲の誤りは [`Deck::range`] の答え。他は前の再生を中断し、範囲の始まりから進み、終わりに `notify` へ知らせる @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の再生を止めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Reach, Option<Hwnd>) -> Result<Result<(), Code>, End>)]
pub fn play(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, reach: Reach, notify: Option<Hwnd>) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    let now = ctx.now();
    let segment = match deck(ctx, id)?.range(reach, now) {
        Ok(segment) => segment,
        Err(code) => return Ok(Err(code)),
    };
    halt(ctx, id, segment.from)?;
    let deck = deck(ctx, id)?;
    let mut player = deck.player();
    player.start(segment, now);
    deck.keep(player);
    deck.notify = notify;
    deck.sounding = true;
    let pcm = deck.media.as_ref().ok_or(state("ファイルの無い装置を鳴らした"))?.clip.pcm;
    let format = super::super::device::sound(pcm);
    ctx.env().outputs.push(Output::Sound(Sound::Open { stream: stream(id), format }));
    if advance(ctx, id)?.is_some() {
        mcimovie::wake(ctx)?;
    }
    Ok(Ok(()))
}

/// 番号 `id` の装置を今の所で止める。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 前の再生を中断し、`notify` があれば終わりを知らせる。一度だけ鳴らすために開いた装置は、映像と音のスレッドが閉じる @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Option<Hwnd>) -> Result<(), End>)]
pub fn stop(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, notify: Option<Hwnd>) -> Result<(), End> {
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    halt(ctx, id, at)?;
    if deck(ctx, id)?.once {
        mcimovie::wake(ctx)?;
    }
    notify.into_iter().try_for_each(|target| tell(ctx, id, target, Notice::Finished))
}

/// 番号 `id` の装置を一時停止する。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 鳴っていれば今の位置で一時停止する。一時停止していれば何も変えない。止まっていれば MCIERR_NONAPPLICABLE_FUNCTION @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 今まで進めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Result<(), Code>, End>)]
pub fn pause(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    let deck = deck(ctx, id)?;
    let mut player = deck.player();
    let paused = player.pause(at);
    deck.keep(player);
    Ok(paused)
}

/// 番号 `id` の装置の一時停止を解く。
///
/// # 契約
/// - 拒む: 印を立てられなければ `End`
/// - 後: 一時停止していれば続きから鳴る。鳴っていれば何も変えない。止まっていれば MCIERR_NONAPPLICABLE_FUNCTION @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Result<(), Code>, End>)]
pub fn resume(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    let now = ctx.now();
    let deck = deck(ctx, id)?;
    let mut player = deck.player();
    let resumed = player.resume(now);
    deck.keep(player);
    match resumed {
        Ok(Resumed::Started) => {
            mcimovie::wake(ctx)?;
            Ok(Ok(()))
        }
        Ok(Resumed::Already) => Ok(Ok(())),
        Err(code) => Ok(Err(code)),
    }
}

/// 番号 `id` の装置の位置を変える。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 範囲の誤りは [`Deck::goal`] の答え。他は前の再生を中断し、行き先で止まる @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Goal) -> Result<Result<(), Code>, End>)]
pub fn seek(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, goal: Goal) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    match deck(ctx, id)?.goal(goal) {
        Ok(at) => halt(ctx, id, at).map(Ok),
        Err(code) => Ok(Err(code)),
    }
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
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    let deck = deck(ctx, id)?;
    let Some(Media { clip, .. }) = &deck.media else {
        return if item == wave_status::STATUS_LENGTH { Ok(Err(Code::UnsupportedFunction)) } else { Err(unsupported(api, WinmmCase::EmptyWaveDevice)) };
    };
    match wave_status::status(item, track, Info { unit: deck.unit, clip, at, travel: deck.travel }) {
        Status::Value(value) => Ok(Ok(value)),
        Status::Fail(code) => Ok(Err(code)),
        Status::Unmeasured => Err(unsupported(api, WinmmCase::UnmeasuredMciFlags)),
    }
}
