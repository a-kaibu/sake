//! フィルタグラフの状態だけで答える方法: AddRef、IBasicAudio、IMediaControl::GetState、IMediaEventEx::SetNotifyFlags。
//!
//! 規則は Windows 実機 (guest/graphmidi.golden・graphevent.golden・comgraph.golden、docs/measured/quartz.md)。

use kome::{Instant, ObjectId, ThreadId};
use sake_host::SoundStream;
use sake_ole32_core::shared::SharedObjects;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Millis, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::QuartzCase;
use crate::graph::{E_FAIL, E_INVALIDARG, Face, Graph};
use crate::notices::Notices;
use crate::playback::FilterState;
use crate::songs::Songs;

#[cfg(test)]
pub(crate) mod tests;

/// S_OK。
pub(crate) const S_OK: u32 = 0;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// AM_MEDIAEVENT_NONOTIFY。
pub const NO_NOTIFY: u32 = 1;

/// 方法の借りる状態。
pub struct View<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 仮想の時計の今。
    pub now: Instant,
    /// フィルタグラフ。
    pub graphs: &'a mut SharedObjects<Face, Graph>,
    /// 読み込んだ音楽。
    pub songs: &'a mut Songs,
    /// 出来事の列 (音楽の流れごと)。
    pub notices: &'a mut BTreeMap<SoundStream, Notices>,
    /// 投函するスレッドごとの、フィルタグラフのポインタと起こす印。
    pub services: &'a mut BTreeMap<ThreadId, (u32, ObjectId)>,
}

/// フィルタグラフでないポインタ。
pub(crate) fn not_graph() -> Halt {
    Halt::Refused(QuartzCase::NotGraph.into())
}

/// ポインタ `this` のフィルタグラフ。
pub(crate) fn graph(graphs: &mut SharedObjects<Face, Graph>, this: ComObject) -> Result<&mut Graph, Halt> {
    graphs.kind_mut(this.0).ok_or(not_graph())
}

/// 出力先 `out` に `word` を書いて `value` を返す。出力先が NULL なら E_POINTER。
fn written(guest: &mut Guest<'_>, out: Va, word: u32, value: u32) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    guest.write(out, &word.to_le_bytes())?;
    Ok(Answer::new(value))
}

/// IUnknown::AddRef。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒み、数があふれれば資源の上限。
///
/// # 契約
/// - 後: 参照を一つ増やし、増やした後の数 @test(a_graph_without_a_song_answers) @test(sake::guests comgraph::the_default_host_matches_windows)
pub fn add_ref(view: View<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(view.graphs.add_ref(this.0, not_graph())?))
}

/// IBasicAudio::put_Volume。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: 音楽を読み込んでいなければ E_NOTIMPL、-10000 から 0 の外は E_INVALIDARG。他は値を覚えて E_FAIL (実機の MIDI の出力は音量を受け付けない)。最後のエラーは変えない @test(the_volume_is_remembered) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub fn put_volume(view: View<'_>, (this, volume): (ComObject, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(graph(view.graphs, this)?.set_volume(volume.0.cast_signed())))
}

/// IBasicAudio::get_Volume。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒み、書けなければ呼び出し元の access violation。
///
/// # 契約
/// - 後: 音楽を読み込んでいなければ何も書かずに E_NOTIMPL、出力先が NULL なら E_POINTER。他は最後に頼まれた音量 (初めは 0) を書いて E_FAIL。最後のエラーは変えない @test(the_volume_is_remembered) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub fn get_volume(mut view: View<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    match graph(view.graphs, this)?.volume() {
        Ok(volume) => written(&mut view.guest, out, volume.cast_unsigned(), E_FAIL),
        Err(refused) => Ok(Answer::new(refused)),
    }
}

/// IBasicAudio::put_Balance。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: 音楽を読み込んでいなければ E_NOTIMPL、他は VFW_E_MONO_AUDIO_HW。最後のエラーは変えない @test(a_graph_without_a_song_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub fn put_balance(view: View<'_>, (this, _balance): (ComObject, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(graph(view.graphs, this)?.balance()))
}

/// IBasicAudio::get_Balance。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒む。
///
/// # 契約
/// - 後: [`put_balance`] と同じ答え。何も書かず、最後のエラーは変えない @test(a_graph_without_a_song_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub fn get_balance(view: View<'_>, (this, _out): (ComObject, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(graph(view.graphs, this)?.balance()))
}

/// IMediaControl::GetState。
///
/// # Errors
///
/// フィルタグラフでないポインタは拒み、書けなければ呼び出し元の access violation。
///
/// # 契約
/// - 後: 出力先が NULL なら E_POINTER。他は今の状態 (止まっている 0、一時停止 1、再生中 2。終わりまで鳴っても 2、音楽を読み込んでいなければ 0) を書いて、待たずに S_OK。最後のエラーは変えない @test(a_graph_without_a_song_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub fn get_state(mut view: View<'_>, (this, _timeout, out): (ComObject, Millis, Va)) -> Result<Answer, Halt> {
    let word = match graph(view.graphs, this)?.song.map(|(_, playback)| playback.state()) {
        None | Some(FilterState::Stopped) => 0,
        Some(FilterState::Paused) => 1,
        Some(FilterState::Running) => 2,
    };
    written(&mut view.guest, out, word, S_OK)
}

/// IMediaEventEx::SetNotifyFlags。
///
/// # Errors
///
/// フィルタグラフでないポインタと、出来事の残る列がある時の AM_MEDIAEVENT_NONOTIFY は拒む。
///
/// # 契約
/// - 後: 0 か AM_MEDIAEVENT_NONOTIFY を覚えて S_OK、他は E_INVALIDARG @test(flags_keep_no_queued_notice) @test(sake::guests graphevent::the_default_host_matches_windows)
pub fn set_notify_flags(view: View<'_>, (this, flags): (ComObject, Number)) -> Result<Answer, Halt> {
    if flags.0 & !NO_NOTIFY != 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let graph = graph(view.graphs, this)?;
    let queued = graph.song.and_then(|(stream, _)| view.notices.get(&stream)).is_some_and(|queue| !queue.is_empty());
    if flags.0 != 0 && queued {
        return Err(Halt::Refused(QuartzCase::NoticesDropped.into()));
    }
    graph.flags = flags.0;
    Ok(Answer::new(S_OK))
}
