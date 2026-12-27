//! 再生・停止・位置の移動。

use sake::win::args::{ComObject, Flags, Number, Offset, Reserved};
use crate::cases::DsoundCase;
use super::super::api::{DS_OK, DSERR_INVALIDCALL, E_INVALIDARG};
use super::super::{Play, playback};
use sake_dsound_core::play;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake::win::api::unsupported;
use sake::win::Reply;
use super::*;

/// 再生の起点を変える直前に出力と通知を同じ時刻まで進める。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(super) fn sync_playback(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    playback::advance(ctx, target)?;
    super::super::notify::scan(ctx, target)
}

/// Play — 状態のビット 1 (ループなら 4 も)。位置は時計に錨を下ろして進む。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 一次バッファのループしない再生は E_INVALIDARG @test(sake::guests dsprimary::the_default_host_matches_windows)。他は再生の錨を現在時刻に据えて DS_OK。ループのビットを覚える @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 再生を始めた後で通知のスレッドの合図に失敗することがある
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Reserved, Number, Flags)) -> Result<Reply, End>)]
pub(crate) fn play(ctx: &mut Ctx<'_, '_, Dsound>, (this, reserved, priority, flags): (ComObject, Reserved, Number, Flags)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::super::api::resolve_buffer(ctx, API, this.0)?;
    let played = buffer(ctx, API, this.0)?;
    let kind = if played.primary.is_some() {
        play::Buffer::Primary
    } else if played.flags & DSBCAPS_LOCDEFER != 0 {
        play::Buffer::Deferred
    } else {
        play::Buffer::Plain
    };
    let looping = match play::looping(kind, play::Asked { reserved: reserved.0, priority: priority.0, flags: flags.0 }) {
        Ok(looping) => looping,
        Err(play::Refusal::InvalidArgument) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(play::Refusal::InvalidCall) => return Ok(Reply::Return(DSERR_INVALIDCALL)),
        Err(play::Refusal::Unmeasured) => return Err(unsupported(API, DsoundCase::DeferredPlayFlags)),
    };
    sync_playback(ctx, target)?;
    let (buffer, env) = buffer_env(ctx, API, this.0)?;
    if buffer.is_playing(now) {
        if looping == buffer.is_looping() {
            return Ok(Reply::Return(DS_OK));
        }
        buffer.pos = buffer.seen_position(now);
    } else if buffer.playing.is_some() {
        buffer.pos = 0;
    }
    buffer.notify_cursor = buffer.pos;
    buffer.notify_total = u64::from(buffer.pos);
    buffer.playing = Some(Play { anchor: now, base: buffer.pos, looping });
    playback::seek(buffer);
    playback::open(buffer, env, target)?;
    let output = buffer.output.is_some();
    super::super::notify::scan(ctx, target)?;
    if output {
        super::super::notify::wake_service(ctx, target)?;
    } else {
        super::super::notify::poke_service(ctx, target)?;
    }
    Ok(Reply::Return(DS_OK))
}

/// Stop — 実機: 止まっていても DS_OK (stop-stopped)。位置は戻らない (pos-after-stop-zero=0)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 再生を止めて位置を保ち DS_OK。止まっていても DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 再生を止めた後で通知のスレッドの合図に失敗することがある
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn stop(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (ComObject,)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::super::api::resolve_buffer(ctx, API, this.0)?;
    sync_playback(ctx, target)?;
    let was_playing;
    {
        let (buffer, env) = buffer_env(ctx, API, this.0)?;
        was_playing = buffer.is_playing(now);
        playback::close(buffer, env, target);
        if buffer.playing.is_some() {
            buffer.pos = buffer.seen_position(now);
            buffer.playing = None;
        }
    }
    if was_playing {
        super::super::notify::scan_stop(ctx, target)?;
    }
    super::super::notify::poke_service(ctx, target)?;
    Ok(Reply::Return(DS_OK))
}

/// SetCurrentPosition — 実機: 範囲の外は E_INVALIDARG (setpos-outside)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 範囲の内なら位置を含むフレームの頭に据えて DS_OK、長さ以上は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsodd::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 位置を変えた後で通知のスレッドの合図に失敗することがある
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Offset)) -> Result<Reply, End>)]
pub(crate) fn set_current_position(ctx: &mut Ctx<'_, '_, Dsound>, (this, pos): (ComObject, Offset)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::super::api::resolve_buffer(ctx, API, this.0)?;
    let asked = buffer(ctx, API, this.0)?;
    if asked.primary.is_some() {
        return Ok(Reply::Return(DSERR_INVALIDCALL));
    }
    if pos.0 >= asked.bytes.get() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let pos = sake_dsound_core::frame::start(pos.0, asked.wave.align);
    sync_playback(ctx, target)?;
    let before = buffer(ctx, API, target)?.position(now);
    {
        let buffer = buffer_mut(ctx, API, this.0)?;
        if !buffer.is_playing(now) {
            buffer.playing = None;
        } else if let Some(play) = buffer.playing.as_mut() {
            play.base = pos;
            play.anchor = now;
        }
        buffer.pos = pos;
        playback::seek(buffer);
    }
    super::super::notify::scan_seek(ctx, target, before, pos)?;
    super::super::notify::poke_service(ctx, target)?;
    Ok(Reply::Return(DS_OK))
}
