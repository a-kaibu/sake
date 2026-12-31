//! IMediaEvent の出来事の列を進める。規則は Windows 実機 (guest/graphevent.golden・graphmidi.golden)。
//!
//! 終わりの出来事は、時刻が過ぎたことを次の呼び出しで列に足す ([`sync`])。イベントは列が空でなければ立て、空なら下ろして終わりの時刻に
//! タイマで立てる ([`reflect`])。状態はここで変え、ホストにさせることは [`Effect`] の列に順に積む。

use kome::{Duration, Instant, ObjectId};
use sake_host::SoundStream;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Ask, Halt};

use crate::controls::{NO_NOTIFY, View, graph};
use crate::graph::{Lamp, Window};
use crate::notices::{EC_CLOCK_CHANGED, EC_COMPLETE, EC_PAUSED, Notices};
use crate::playback::Completion;

#[cfg(test)]
mod tests;

/// 状態を変えた後にホストがすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// 音楽を鳴らし始める。
    Play {
        /// 音の流れ。
        stream: SoundStream,
        /// 鳴らし始める時刻。
        at: Instant,
        /// 音楽の時刻。
        from: Duration,
        /// 音楽のファイルの中身。
        file: Vec<u8>,
    },
    /// ホストの音の流れを閉じる。
    Close(SoundStream),
    /// 知らせのメッセージを一つ投函する。
    Post(Window),
    /// 出来事のイベントを列の様子に合わせる。
    Lamp {
        /// イベントとタイマ。
        lamp: Lamp,
        /// 出来事が残っているか (残っていればイベントを立てる)。
        waiting: bool,
        /// タイマで立てる時刻 (無ければタイマを止める)。
        due: Option<Instant>,
    },
    /// 投函するスレッドを起こす印を立てる。
    Wake(ObjectId),
}

impl Ask for Effect {
    type Reply = u32;
}

/// フィルタグラフ `this` の出来事の列 (音楽を読み込んでいなければ無い)。
fn queue<'v>(view: &'v mut View<'_>, this: ComObject) -> Result<Option<&'v mut Notices>, Halt> {
    let Some((stream, _)) = graph(view.graphs, this)?.song else { return Ok(None) };
    Ok(Some(view.notices.entry(stream).or_default()))
}

/// 列に出来事 `code` を足し、宛先があれば知らせを投函する (通知を止めているか音楽が無ければ何もしない)。
pub(crate) fn emit(view: &mut View<'_>, this: ComObject, code: u32, effects: &mut Vec<Effect>) -> Result<(), Halt> {
    let &mut crate::graph::Graph { flags, window, .. } = graph(view.graphs, this)?;
    if flags & NO_NOTIFY == 0
        && let Some(queue) = queue(view, this)?
    {
        queue.push(code);
        effects.extend(window.map(Effect::Post));
    }
    Ok(())
}

/// 止まっていたグラフを動かした: 初めての一度は EC_CLOCK_CHANGED、続けて EC_PAUSED。
pub(crate) fn left_stop(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<(), Halt> {
    if !graph(view.graphs, this)?.clocked {
        emit(view, this, EC_CLOCK_CHANGED, effects)?;
        graph(view.graphs, this)?.clocked = true;
    }
    emit(view, this, EC_PAUSED, effects)
}

/// 終わりの時刻を過ぎていれば EC_COMPLETE を列に足す。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: 上の通り。一度の再生に一度だけ @test(the_end_is_told_once)
pub fn sync(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<(), Halt> {
    let now = view.now;
    let reached = graph(view.graphs, this)?.song.as_mut().is_some_and(|(_, playback)| playback.completion(now) == Completion::Reached);
    if reached {
        emit(view, this, EC_COMPLETE, effects)?;
    }
    Ok(())
}

/// イベントを列の様子に合わせる。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: イベントのあるグラフなら、列が空でなければ立て、空なら下ろして終わりの時刻に立てる @test(the_end_is_told_once)
pub fn reflect(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<(), Halt> {
    let &mut crate::graph::Graph { lamp: Some(lamp), song, .. } = graph(view.graphs, this)? else { return Ok(()) };
    let waiting = queue(view, this)?.is_some_and(|queue| !queue.is_empty());
    let due = song.and_then(|(_, playback)| playback.due()).filter(|_| !waiting);
    effects.push(Effect::Lamp { lamp, waiting, due });
    Ok(())
}

/// 再生の状態を変えた後: イベントを合わせ、投函するスレッドを起こして期限を取り直させる。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: [`reflect`] の後、投函するスレッドがあれば起こす @test(the_end_is_told_once)
pub fn reschedule(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<(), Halt> {
    reflect(view, this, effects)?;
    effects.extend(graph(view.graphs, this)?.service.map(|(_, wake)| Effect::Wake(wake)));
    Ok(())
}

/// 終わりの知らせが列にあるか。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: EC_COMPLETE が列にあるか @test(the_end_is_told_once)
pub fn completes(view: &mut View<'_>, this: ComObject) -> Result<bool, Halt> {
    Ok(queue(view, this)?.is_some_and(|queue| queue.completes()))
}

/// 一番古い出来事を取り出し、イベントを合わせる。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: 取り出した出来事。無ければ何も変えない @test(the_end_is_told_once)
pub fn take_notice(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<Option<u32>, Halt> {
    let code = queue(view, this)?.and_then(Notices::pop);
    if code.is_some() {
        reflect(view, this, effects)?;
    }
    Ok(code)
}

/// 0 ミリ秒の終わりの待ち: 一番古い出来事を一つ取り出し、それが EC_COMPLETE だったか。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: 上の通り。イベントを合わせる @test(the_end_is_told_once)
pub fn poll_completion(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<bool, Halt> {
    let found = queue(view, this)?.and_then(Notices::pop) == Some(EC_COMPLETE);
    reflect(view, this, effects)?;
    Ok(found)
}

/// 待てる終わりの待ち: EC_COMPLETE まで取り出して捨て、あったか。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: 上の通り。イベントを合わせる @test(the_end_is_told_once)
pub fn drain_to_completion(view: &mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<bool, Halt> {
    let found = queue(view, this)?.is_some_and(Notices::drain_to_completion);
    reflect(view, this, effects)?;
    Ok(found)
}
