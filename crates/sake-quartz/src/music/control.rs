//! 再生・一時停止・停止と、状態と完了の待ち。

use sake_save::Save;
use sake::win::args::{ComObject, Millis};
use kome::{Deadline, Instant, Interruptible, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::api::{Dll, unsupported};
use sake_quartz_core::cases::QuartzCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::{Pending, Reply, state};
use sake_quartz_core::playback::FilterState;
use super::super::events::{self, Out};
use sake_quartz_core::notices::EC_COMPLETE;
use super::super::{Quartz, needs};
use super::*;
use sake_quartz_core::events::{completes, drain_to_completion, poll_completion, sync};

/// IMediaEvent::WaitForCompletion。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 出来事の番号に 0 を書き (NULL でも確かめず、書けなければ access violation)、再生中でないか終わりの知らせを受け取り済みなら VFW_E_WRONG_STATE、終わっていれば EC_COMPLETE を書いて S_OK (知らせは一度の再生に一度)。他は終わりか期限まで呼んだスレッドを止め、[`woken`] で答える。待たなければ最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Millis, Va)) -> Result<Reply, End>)]
pub(crate) fn wait_for_completion(ctx: &mut Ctx<'_, '_, Quartz>, (this, millis, code): (ComObject, Millis, Va)) -> Result<Reply, End> {
    const API: &str = "IMediaEvent::WaitForCompletion";
    let now = ctx.now();
    events::acted(ctx, API, |view, effects| sync(view, this, effects))?;
    if graph(ctx, API, this.0)?.flags != 0 {
        return Err(unsupported(API, QuartzCase::WaitWithoutNotices));
    }
    let Some(playback) = graph(ctx, API, this.0)?.song.map(|(_, playback)| playback).filter(|playback| playback.state() == FilterState::Running) else {
        return told(ctx, code, 0, VFW_E_WRONG_STATE);
    };
    if !events::acted(ctx, API, |view, _| completes(view, this))? && playback.due().is_none() {
        return told(ctx, code, 0, VFW_E_WRONG_STATE);
    }
    // 0 ミリ秒の待ちは一つだけ取り出し、待てる呼び出しは終わりの知らせまで全て捨てる。
    let found = events::acted(ctx, API, |view, effects| if millis.0 == 0 { poll_completion(view, this, effects) } else { drain_to_completion(view, this, effects) })?;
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
    pub(crate) graph: u32,
    /// 出来事の番号を書く先。
    pub(crate) code: Va,
    /// この時刻より後に解ければ、列に残るものの後始末をする (時計の終わりを越えるなら無し)。
    pub(crate) peeks: Option<Instant>,
    /// GetEvent の待ちなら、引数の書き先と期限。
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
    events::acted(ctx, API, |view, effects| sync(view, ComObject(this), effects))?;
    let Some((_, playback)) = ctx.dll_mut().graphs.kind(this).and_then(|graph| graph.song) else { return Err(changed) };
    if peeks.is_some_and(|from| from < now) {
        needs::peeked(ctx, API)?;
    }
    if playback.state() != FilterState::Running {
        return Err(changed);
    }
    if events::acted(ctx, API, |view, effects| drain_to_completion(view, ComObject(this), effects))? {
        told(ctx, code, EC_COMPLETE, S_OK)
    } else if playback.due().is_some() {
        Ok(Reply::Return(E_ABORT))
    } else {
        Err(changed)
    }
}
