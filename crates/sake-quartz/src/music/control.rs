//! 再生・一時停止・停止と、状態と完了の待ち。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, Millis};
use kome::{Deadline, Instant, Interruptible, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::host::{Output, Sound};
use sake::win::api::{Dll, unsupported};
use crate::cases::QuartzCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::{Pending, Reply, state};
use super::super::playback::FilterState;
use super::super::events::{self, Out};
use super::super::notices::{EC_COMPLETE, EC_PAUSED};
use super::super::{Quartz, needs};
use super::*;

/// IMediaControl::Run。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、音楽を読み込んでいないフィルタグラフは `End`
/// - 後: 今から鳴り始め、ファイルと鳴らし始める所をホストへ渡す (終わりからなら渡さない)。再生中なら何も変えない。答えは [`started`] @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 失敗: 変えうる ctx — 鳴らし始めた後で最後のエラーを書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn run(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IMediaControl::Run";
    let at = ctx.now();
    let (stream, playback) = loaded(ctx, API, this.0)?;
    let (before, from) = playback.run(at);
    let sounding = playback.left(at).sounding;
    if let Some(from) = from
        && sounding
    {
        let file = ctx.dll().songs.files.get(&stream).ok_or(state("音楽の中身が無い"))?.clone();
        ctx.env().outputs.push(Output::Sound(Sound::Music { stream, at, from, file }));
    }
    if before == FilterState::Stopped {
        events::left_stop(ctx, API, this.0)?;
    }
    events::reschedule(ctx, API, this.0)?;
    started(ctx, before)
}

/// IMediaControl::Pause。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、音楽を読み込んでいないフィルタグラフは `End`
/// - 後: 今の所で一時停止し、鳴っている途中ならホストの流れを閉じる。答えは [`started`] @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 失敗: 変えうる ctx — 一時停止した後で最後のエラーを書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn pause(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IMediaControl::Pause";
    let now = ctx.now();
    let (stream, playback) = loaded(ctx, API, this.0)?;
    let before = playback.pause(now);
    silence(ctx, stream, before);
    match before.state {
        FilterState::Stopped => events::left_stop(ctx, API, this.0)?,
        FilterState::Running => events::emit(ctx, API, this.0, EC_PAUSED)?,
        FilterState::Paused => {}
    }
    events::reschedule(ctx, API, this.0)?;
    started(ctx, before.state)
}

/// IMediaControl::Stop。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 止めて S_OK。鳴っている途中ならホストの流れを閉じる。再生中か一時停止中だったなら最後のエラーは 0、止まっていたか音楽を読み込んでいなければ変えない @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 失敗: 変えうる ctx — 止めた後で最後のエラーを書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn stop(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
    let now = ctx.now();
    events::sync(ctx, "IMediaControl::Stop", this.0)?;
    let Some((stream, playback)) = graph(ctx, "IMediaControl::Stop", this.0)?.song.as_mut() else { return Ok(Reply::Return(S_OK)) };
    let (stream, before) = (*stream, playback.stop(now));
    silence(ctx, stream, before);
    events::reschedule(ctx, "IMediaControl::Stop", this.0)?;
    match before.state {
        FilterState::Stopped => Ok(Reply::Return(S_OK)),
        FilterState::Paused | FilterState::Running => cleared(ctx, S_OK),
    }
}

/// IMediaControl::GetState。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 出力先が NULL なら E_POINTER。他は今の状態 (止まっている 0、一時停止 1、再生中 2。終わりまで鳴っても 2、音楽を読み込んでいなければ 0) を書いて、待たずに S_OK。最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Millis, Va)) -> Result<Reply, End>)]
pub(crate) fn get_state(ctx: &mut Ctx<'_, '_, Quartz>, (this, _timeout, out): (ComObject, Millis, Va)) -> Result<Reply, End> {
    let state = graph(ctx, "IMediaControl::GetState", this.0)?.song.map(|(_, playback)| playback.state()).absent(Absent::Unset, FilterState::Stopped);
    let word = match state {
        FilterState::Stopped => 0,
        FilterState::Paused => 1,
        FilterState::Running => 2,
    };
    answer(ctx, out, word, S_OK)
}

/// 出力先 `out` に `word` を書いて `value` を返す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 出力先が NULL なら E_POINTER。書けなければ呼び出し元の access violation @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Va, u32, u32) -> Result<Reply, End>)]
pub(super) fn answer(ctx: &mut Ctx<'_, '_, Quartz>, out: Va, word: u32, value: u32) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    Ok(match ctx.write_or_raise(out, &word.to_le_bytes())? {
        Ok(()) => Reply::Return(value),
        Err(reply) => reply,
    })
}

/// IMediaEvent::WaitForCompletion。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 出来事の番号に 0 を書き (NULL でも確かめず、書けなければ access violation)、再生中でないか終わりの知らせを受け取り済みなら VFW_E_WRONG_STATE、終わっていれば EC_COMPLETE を書いて S_OK (知らせは一度の再生に一度)。他は終わりか期限まで呼んだスレッドを止め、[`woken`] で答える。待たなければ最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Millis, Va)) -> Result<Reply, End>)]
pub(crate) fn wait_for_completion(ctx: &mut Ctx<'_, '_, Quartz>, (this, millis, code): (ComObject, Millis, Va)) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::WaitForCompletion";
    let now = ctx.now();
    events::sync(ctx, API, this.0)?;
    if graph(ctx, API, this.0)?.flags != 0 {
        return Err(unsupported(API, QuartzCase::WaitWithoutNotices));
    }
    let Some(playback) = graph(ctx, API, this.0)?.song.map(|(_, playback)| playback).filter(|playback| playback.state() == FilterState::Running) else {
        return told(ctx, code, 0, VFW_E_WRONG_STATE);
    };
    if !events::completes(ctx, API, this.0)? && playback.due().is_none() {
        return told(ctx, code, 0, VFW_E_WRONG_STATE);
    }
    // 0 ミリ秒の待ちは一つだけ取り出し、待てる呼び出しは終わりの知らせまで全て捨てる。
    let found = if millis.0 == 0 { events::poll_completion(ctx, API, this.0)? } else { events::drain_to_completion(ctx, API, this.0)? };
    if found {
        return told(ctx, code, EC_COMPLETE, S_OK);
    }
    if let Err(reply) = ctx.write_or_raise(code, &0_u32.to_le_bytes())? {
        return Ok(reply);
    }
    if millis.0 == 0 {
        return Ok(Reply::Return(E_ABORT));
    }
    let Some(due) = playback.due() else { return told(ctx, code, 0, VFW_E_WRONG_STATE) };
    let deadline = match needs::deadline(ctx, millis.0) {
        Deadline::Never => Deadline::At(due),
        Deadline::At(limit) => Deadline::At(limit.min(due)),
    };
    let waiting = Waiting { graph: this.0, code, peeks: now.checked_add(PEEK), taking: None };
    let thread = ctx.thread();
    match or_limit(ctx.env().kernel.wait(thread, &[], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().waiting.insert(thread, waiting);
            Ok(Reply::Block(Pending::Leaf(Dll::Quartz)))
        }
        Ok(WaitStart::Done(_)) => answered(ctx, waiting),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 出来事の番号 `event` を書いて `value` を返す (NULL を確かめない)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書けなければ呼び出し元の access violation @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Va, u32, u32) -> Result<Reply, End>)]
pub(super) fn told(ctx: &mut Ctx<'_, '_, Quartz>, code: Va, event: u32, value: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(code, &event.to_le_bytes())? {
        Ok(()) => Reply::Return(value),
        Err(reply) => reply,
    })
}

/// 音楽の終わりの待ち (IMediaEvent::WaitForCompletion)。終わりの時刻か期限で解ける。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) struct Waiting {
    /// 待っているフィルタグラフのポインタ。
    #[save(1)]
    pub(crate) graph: u32,
    /// 出来事の番号を書く先。
    #[save(2)]
    pub(crate) code: Va,
    /// この時刻より後に解ければ、列に残るものの後始末をする (時計の終わりを越えるなら無し)。
    #[save(3)]
    pub(crate) peeks: Option<Instant>,
    /// GetEvent の待ちなら、引数の書き先と期限。
    #[save(4, absent = None)]
    pub(crate) taking: Option<Out>,
}

/// 止めていたスレッドの、終わりの待ちが解けた。
///
/// # 契約
/// - 拒む: 待っていないスレッドは `End`。[`answered`] の拒むもの
/// - 後: 待ちを忘れて、[`answered`] の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 待ちを忘れた後で止まる
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, Quartz>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let waiting = ctx.dll_mut().waiting.remove(&thread).ok_or(state("音楽の終わりを待っていないスレッド"))?;
    match waiting.taking {
        Some(out) => events::woken(ctx, waiting, out),
        None => answered(ctx, waiting),
    }
}

/// 終わりの待ちの答え。
///
/// # 契約
/// - 拒む: 待つ間に別のスレッドが止めるか解放したフィルタグラフは `Unsupported`。[`needs::peeked`] の拒むもの
/// - 後: 終わっていれば EC_COMPLETE を書いて S_OK、他は期限が来たので E_ABORT。時刻 `peeks` より後なら、列に残るものの後始末 ([`needs::peeked`])。他は最後のエラーを変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Waiting) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Quartz>, Waiting { graph: this, code, peeks, taking: _ }: Waiting) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::WaitForCompletion";
    let now = ctx.now();
    let changed = unsupported(API, QuartzCase::ChangedWhileWaiting);
    events::sync(ctx, API, this)?;
    let Some((_, playback)) = ctx.dll_mut().graphs.kind(this).and_then(|graph| graph.song) else { return Err(changed) };
    if peeks.is_some_and(|from| from < now) {
        needs::peeked(ctx, API)?;
    }
    if playback.state() != FilterState::Running {
        return Err(changed);
    }
    if events::drain_to_completion(ctx, API, this)? {
        told(ctx, code, EC_COMPLETE, S_OK)
    } else if playback.due().is_some() {
        Ok(Reply::Return(E_ABORT))
    } else {
        Err(changed)
    }
}
