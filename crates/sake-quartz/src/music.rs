//! フィルタグラフが鳴らす MIDI の音楽: IGraphBuilder の RenderFile、IMediaControl の再生・一時停止・停止、IMediaEvent の終わりの待ち、
//! IBasicAudio の音量。
//!
//! 規則は Windows 実機 (guest/graphmidi.golden、docs/measured/quartz.md)。音の合成はホストの仕事で、ここはファイルと鳴らし始める所を
//! ホストへ渡し ([`Sound::Music`])、ゲストに見える終わりの時刻と状態だけを仮想の時計で持つ ([`super::playback`])。
//! 実機の MIDI の出力は音量を受け付けない (E_FAIL) が、頼まれた値は覚えて答えるので、ホストへ音量は渡さない。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use kome::{ObjectId, ThreadId};
use sake::win::args::{ComObject, Millis, Number};
use sake_ordered::BTreeMap;

use kome::{Deadline, Duration, Instant, Interruptible, IoId, WaitMode, WaitStart};

use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::{Dll, unsupported};
use crate::cases::QuartzCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::Finished;
use sake::win::kernel32::file::{Started, Unstarted, whole_bytes};
use sake::win::ole32::com::S_OK;
use sake::win::{Answered, Pending, Reply, Whole, state};

use super::playback::{FilterState, Left, Playback};
use super::events::{self, Lamp, Out};
use super::notices::{EC_COMPLETE, EC_PAUSED};
use sake_quartz_core::score::{self, Gap, Unread};
use super::{Quartz, needs};

/// S_FALSE (再生と一時停止を始めたが、まだ済んでいない)。
const S_FALSE: u32 = 1;
/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_ABORT (期限までに終わらなかった)。
const E_ABORT: u32 = 0x8000_4004;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// VFW_E_NOT_FOUND。
pub(super) const VFW_E_NOT_FOUND: u32 = 0x8004_0216;
/// VFW_E_WRONG_STATE。
const VFW_E_WRONG_STATE: u32 = 0x8004_0227;
/// VFW_E_MONO_AUDIO_HW (左右の釣り合いを変えられない)。
const VFW_E_MONO_AUDIO_HW: u32 = 0x8004_0253;
/// 空のファイルの答え (実機で測った値)。
const UNKNOWN_FILE: u32 = 0x8004_0265;
/// MIDI の見出しで始まる壊れたファイルの答え (Windows 11 で測った値)。
const BROKEN_FILE: u32 = 0x8004_0266;
/// 終わりの待ちが列を覗く間隔 (10 ミリ秒)。これより長い待ちだけが覗く。
const PEEK: Duration = Duration::from_nanos(10_000_000);
/// IBasicAudio の音量の下限 (百分の一デシベル)。上限は 0。
const VOLUME_FLOOR: i32 = -10_000;


/// 一つのフィルタグラフの、音楽の状態。
#[derive(Clone, Copy, Debug, Default, Save)]
pub struct Graph {
    /// 読み込んだ音楽の流れと再生。
    #[save(1)]
    pub(super) song: Option<(SoundStream, Playback)>,
    /// 最後に頼まれた音量。
    #[save(2)]
    volume: i32,
    /// GetEventHandle のイベント。
    #[save(3, absent = None)]
    pub(super) lamp: Option<Lamp>,
    /// SetNotifyFlags の旗 (AM_MEDIAEVENT_NONOTIFY は 1)。
    #[save(4, absent = 0)]
    pub(super) flags: u32,
    /// EC_CLOCK_CHANGED を出したか。
    #[save(5, absent = false)]
    pub(super) clocked: bool,
    /// SetNotifyWindow の宛先。
    #[save(6, absent = None)]
    pub(super) window: Option<events::Window>,
    /// 終わりの時刻にメッセージを投函するスレッドと、それを起こす印。
    #[save(7, absent = None)]
    pub(super) service: Option<(ThreadId, ObjectId)>,
}

impl Graph {
    /// IBasicAudio::put_Volume の答え。
    ///
    /// # 契約
    /// - 後: 音楽を読み込んでいなければ E_NOTIMPL、-10000 から 0 の外は E_INVALIDARG。他は値を覚えて E_FAIL @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
    /// - 変える: self.volume
    ///
    /// 篩型で絞らない: 音量はどの値でも (範囲は中で確かめる)
    #[flux_rs::spec(fn(&mut Self, i32) -> u32)]
    fn set_volume(&mut self, volume: i32) -> u32 {
        if self.song.is_none() {
            return E_NOTIMPL;
        }
        if !(VOLUME_FLOOR..=0).contains(&volume) {
            return E_INVALIDARG;
        }
        self.volume = volume;
        E_FAIL
    }

    /// IBasicAudio::get_Volume の書く音量。
    ///
    /// # 契約
    /// - 拒む: 音楽を読み込んでいなければ E_NOTIMPL
    /// - 後: 最後に頼まれた音量 (初めは 0) @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 音量はどの値でも (覚えた値を返すだけ)
    const fn volume(&self) -> Result<i32, u32> {
        if self.song.is_none() { Err(E_NOTIMPL) } else { Ok(self.volume) }
    }

    /// 左右の釣り合いの方法の答え。
    ///
    /// # 契約
    /// - 後: 音楽を読み込んでいなければ E_NOTIMPL、他は VFW_E_MONO_AUDIO_HW @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 決まった二つの値を返すだけ
    const fn balance(&self) -> u32 {
        if self.song.is_none() { E_NOTIMPL } else { VFW_E_MONO_AUDIO_HW }
    }
}

/// 読み込んだ音楽と、読み込み中のファイル。
#[derive(Debug, Default, Save)]
pub(super) struct Songs {
    /// 音楽のファイルの中身 (流れごと)。
    #[save(1)]
    files: BTreeMap<SoundStream, Vec<u8>>,
    /// 読み込み中のファイルを頼んだフィルタグラフのポインタ (要求の番号ごと、[`super::READS`])。
    #[save(2)]
    reads: BTreeMap<IoId, u32>,
    /// 作った流れの数。
    #[save(3)]
    made: u32,
}

impl Songs {
    /// 中身 `file` の音楽の新しい流れ。
    ///
    /// # 契約
    /// - 拒む: 番号を使い切れば `None` で何も変えない
    /// - 後: どの音の流れとも違う番号で中身を覚える @test(sake::quartz quartz::a_song_goes_to_the_host)
    /// - 変える: self.files, self.made
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<SoundStream>)]
    fn insert(&mut self, file: &[u8]) -> Option<SoundStream> {
        let stream = SoundStream(sake_quartz_core::time::numbered(self.made)?);
        self.made = self.made.checked_add(1)?;
        self.files.insert(stream, file.to_vec());
        Some(stream)
    }
}

impl Quartz {
    /// 待っていたスレッドの終わった読み込みを忘れる。
    pub(super) fn forget_read(&mut self, io: IoId) {
        self.songs.reads.remove(&io);
    }
}

/// `this` のフィルタグラフの音楽の状態を借りる。
#[flux_rs::spec(fn(&mut Ctx<Quartz>, &str, u32) -> Result<&mut Graph, End>)]
pub(super) fn graph<'c>(ctx: &'c mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<&'c mut Graph, End> {
    ctx.dll_mut().graphs.kind_mut(this).ok_or(unsupported(api, QuartzCase::NotGraph))
}

/// 解放したフィルタグラフの音楽を止めて忘れる。
///
/// # 契約
/// - 後: 鳴っている途中ならホストの流れを閉じ、中身を捨てる @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — イベントを放す途中で止まる
pub(super) fn forget(ctx: &mut Ctx<'_, '_, Quartz>, graph: Graph) -> Result<(), End> {
    if let Some((_, wake)) = graph.service {
        ctx.raise_signal(wake)?;
    }
    events::put_out(ctx, graph.lamp)?;
    let Some((stream, playback)) = graph.song else { return Ok(()) };
    let left = playback.left(ctx.now());
    silence(ctx, stream, left);
    ctx.dll_mut().songs.files.remove(&stream);
    ctx.dll_mut().notices.remove(&stream);
    Ok(())
}

/// 鳴っている途中だった流れを閉じる。
///
/// # 契約
/// - 後: `left` が鳴っている途中ならホストの流れを閉じる @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 変える: ctx
fn silence(ctx: &mut Ctx<'_, '_, Quartz>, stream: SoundStream, left: Left) {
    if left.sounding {
        ctx.env().outputs.push(Output::Sound(Sound::Close { stream }));
    }
}

/// 最後のエラーを 0 にして `answer` を返す。
#[flux_rs::spec(fn(&mut Ctx<Quartz>, u32) -> Result<Reply, End>)]
fn cleared(ctx: &mut Ctx<'_, '_, Quartz>, answer: u32) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(answer))
}

/// IGraphBuilder::RenderFile。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、NULL でない再生の並び、音楽を読み込んだ後の二度目、無いの他の理由で開けないファイルは `End`
/// - 後: 名前が NULL なら E_POINTER (最後のエラーは変えない)、無いファイルは ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で VFW_E_NOT_FOUND、空のファイルは 0x80040265。他はファイルの読み込みを出してスレッドを止め、[`settled`] で答える @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn render_file(ctx: &mut Ctx<'_, '_, Quartz>, (this, name, list): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IGraphBuilder::RenderFile";
    let rendered = graph(ctx, API, this.0)?.song.is_some();
    if list.get() != 0 {
        return Err(unsupported(API, QuartzCase::PlayList));
    }
    if name.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if rendered {
        return Err(unsupported(API, QuartzCase::SecondRender));
    }
    let path = match needs::song_path(ctx, API, name.get())? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    match needs::read_song(ctx, &path)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().songs.reads.insert(io, this.0);
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Quartz), answer: None }))
        }
        Ok(Started::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, VFW_E_NOT_FOUND),
        Ok(Started::Empty) => cleared(ctx, UNKNOWN_FILE),
        Err(Unstarted::NoDirectory) => ctx.fail(WinError::PATH_NOT_FOUND, VFW_E_NOT_FOUND),
        Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, QuartzCase::UnopenableFile)),
    }
}

/// 音楽のファイルの読み込みが終端した。中身から終わりの時刻を決め、ファイルを閉じて答える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイル、解放したフィルタグラフは `End`。失敗か取消の終端、読む途中で変わったファイル、MIDI でない中身と測っていない形は `Unsupported`
/// - 後: 読める MIDI ならフィルタグラフの頭で止まった音楽にして S_OK、壊れた MIDI なら何も読み込まずに 0x80040266。最後のエラーは 0 @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Finished) -> Result<Answered, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Quartz>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    const API: &str = "IGraphBuilder::RenderFile";
    let this = ctx.dll_mut().songs.reads.remove(&io).ok_or(state("覚えていない音楽のファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる音楽のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(API, QuartzCase::UnopenableFile))?;
    let value = match score::length(bytes) {
        Ok(length) => {
            let stream = ctx.dll_mut().songs.insert(bytes).ok_or(End::Limit(kome::Resource::Objects))?;
            graph(ctx, API, this)?.song = Some((stream, Playback::new(Duration::from_nanos(length))));
            S_OK
        }
        Err(Unread::Empty) => UNKNOWN_FILE,
        Err(Unread::Broken) => BROKEN_FILE,
        Err(Unread::Unmeasured(gap)) => {
            let case = match gap {
                Gap::Division => QuartzCase::MidiDivision,
                Gap::TooLong => QuartzCase::MidiTooLong,
                Gap::NotMidi => QuartzCase::NotMidi,
            };
            return Err(unsupported(API, case));
        }
    };
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value, error: WinError::SUCCESS })
}

/// 止まっていたなら最後のエラーを 0 にして S_FALSE、他は最後のエラーを変えずに S_OK (実機は止まった所からの用意を別のスレッドで進める)。
///
/// # 契約
/// - 拒む: スレッド環境に書けなければ `End`
/// - 後: 上の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn started(ctx: &mut Ctx<'_, '_, Quartz>, before: FilterState) -> Result<Reply, End> {
    match before {
        FilterState::Stopped => cleared(ctx, S_FALSE),
        FilterState::Paused | FilterState::Running => Ok(Reply::Return(S_OK)),
    }
}

/// 終わりの出来事を列に足してから、読み込んだ音楽の流れと再生の状態。
fn loaded<'c>(ctx: &'c mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(SoundStream, &'c mut Playback), End> {
    events::sync(ctx, api, this)?;
    let (stream, playback) = graph(ctx, api, this)?.song.as_mut().ok_or(unsupported(api, QuartzCase::EmptyGraph))?;
    Ok((*stream, playback))
}

/// IMediaControl::Run。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、音楽を読み込んでいないフィルタグラフは `End`
/// - 後: 今から鳴り始め、ファイルと鳴らし始める所をホストへ渡す (終わりからなら渡さない)。再生中なら何も変えない。答えは [`started`] @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鳴らし始めた後で最後のエラーを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn run(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一時停止した後で最後のエラーを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn pause(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 止めた後で最後のエラーを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Quartz>, (this,): (ComObject,)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Millis, Va)) -> Result<Reply, End>)]
pub(super) fn get_state(ctx: &mut Ctx<'_, '_, Quartz>, (this, _timeout, out): (ComObject, Millis, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Va, u32, u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Quartz>, out: Va, word: u32, value: u32) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を書いた後で待ちを始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Millis, Va)) -> Result<Reply, End>)]
pub(super) fn wait_for_completion(ctx: &mut Ctx<'_, '_, Quartz>, (this, millis, code): (ComObject, Millis, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Va, u32, u32) -> Result<Reply, End>)]
fn told(ctx: &mut Ctx<'_, '_, Quartz>, code: Va, event: u32, value: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(code, &event.to_le_bytes())? {
        Ok(()) => Reply::Return(value),
        Err(reply) => reply,
    })
}

/// 音楽の終わりの待ち (IMediaEvent::WaitForCompletion)。終わりの時刻か期限で解ける。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Waiting {
    /// 待っているフィルタグラフのポインタ。
    #[save(1)]
    pub(super) graph: u32,
    /// 出来事の番号を書く先。
    #[save(2)]
    pub(super) code: Va,
    /// この時刻より後に解ければ、列に残るものの後始末をする (時計の終わりを越えるなら無し)。
    #[save(3)]
    pub(super) peeks: Option<Instant>,
    /// GetEvent の待ちなら、引数の書き先と期限。
    #[save(4, absent = None)]
    pub(super) taking: Option<Out>,
}

/// 止めていたスレッドの、終わりの待ちが解けた。
///
/// # 契約
/// - 拒む: 待っていないスレッドは `End`。[`answered`] の拒むもの
/// - 後: 待ちを忘れて、[`answered`] の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを忘れた後で止まる
pub(super) fn woken(ctx: &mut Ctx<'_, '_, Quartz>) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせを受け取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Waiting) -> Result<Reply, End>)]
fn answered(ctx: &mut Ctx<'_, '_, Quartz>, Waiting { graph: this, code, peeks, taking: _ }: Waiting) -> Result<Reply, End> {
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

/// IBasicAudio::put_Volume。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 音楽を読み込んでいなければ E_NOTIMPL、-10000 から 0 の外は E_INVALIDARG。他は値を覚えて E_FAIL (実機の MIDI の出力は音量を受け付けない)。最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn put_volume(ctx: &mut Ctx<'_, '_, Quartz>, (this, volume): (ComObject, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(graph(ctx, "IBasicAudio::put_Volume", this.0)?.set_volume(volume.0.cast_signed())))
}

/// IBasicAudio::get_Volume。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 音楽を読み込んでいなければ何も書かずに E_NOTIMPL、出力先が NULL なら E_POINTER。他は最後に頼まれた音量 (初めは 0) を書いて E_FAIL。最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume(ctx: &mut Ctx<'_, '_, Quartz>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    match graph(ctx, "IBasicAudio::get_Volume", this.0)?.volume() {
        Ok(volume) => answer(ctx, out, volume.cast_unsigned(), E_FAIL),
        Err(refused) => Ok(Reply::Return(refused)),
    }
}

/// IBasicAudio::put_Balance。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: [`Graph::balance`] の答え。何も書かず、最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn put_balance(ctx: &mut Ctx<'_, '_, Quartz>, (this, _balance): (ComObject, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(graph(ctx, "IBasicAudio::put_Balance", this.0)?.balance()))
}

/// IBasicAudio::get_Balance。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: [`Graph::balance`] の答え。何も書かず、最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_balance(ctx: &mut Ctx<'_, '_, Quartz>, (this, _out): (ComObject, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(graph(ctx, "IBasicAudio::get_Balance", this.0)?.balance()))
}
