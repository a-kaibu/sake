//! フィルタグラフが鳴らす MIDI の音楽: IGraphBuilder の RenderFile、IMediaControl の再生・一時停止・停止、IMediaEvent の終わりの待ち、
//! IBasicAudio の音量。
//!
//! 規則は Windows 実機 (guest/graphmidi.golden、docs/measured/quartz.md)。音の合成はホストの仕事で、ここはファイルと鳴らし始める所を
//! ホストへ渡し ([`Sound::Music`])、ゲストに見える終わりの時刻と状態だけを仮想の時計で持つ ([`super::playback`])。
//! 実機の MIDI の出力は音量を受け付けない (E_FAIL) が、頼まれた値は覚えて答えるので、ホストへ音量は渡さない。

mod control;
use self::control::answer;
pub(super) use self::control::{run, pause, stop, get_state, wait_for_completion, Waiting, woken};
mod loading;
use self::loading::{cleared, started, loaded};
pub(super) use self::loading::{render_file, settled};
#[cfg(kani)]
mod proofs;

use sake_save::Save;
use kome::{ObjectId, ThreadId};
use sake::win::args::{ComObject, Number};
use sake_ordered::BTreeMap;

use kome::{Duration, IoId};

use sake::end::End;
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::unsupported;
use crate::cases::QuartzCase;
use sake::win::ctx::Ctx;
use sake::win::Reply;

use super::playback::{Left, Playback};
use super::events::{self, Lamp};
use super::Quartz;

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
    const fn volume(&self) -> Result<i32, u32> {
        if self.song.is_none() { Err(E_NOTIMPL) } else { Ok(self.volume) }
    }

    /// 左右の釣り合いの方法の答え。
    ///
    /// # 契約
    /// - 後: 音楽を読み込んでいなければ E_NOTIMPL、他は VFW_E_MONO_AUDIO_HW @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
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
fn silence(ctx: &mut Ctx<'_, '_, Quartz>, stream: SoundStream, left: Left) {
    if left.sounding {
        ctx.env().outputs.push(Output::Sound(Sound::Close { stream }));
    }
}

/// IBasicAudio::put_Volume。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 音楽を読み込んでいなければ E_NOTIMPL、-10000 から 0 の外は E_INVALIDARG。他は値を覚えて E_FAIL (実機の MIDI の出力は音量を受け付けない)。最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn put_volume(ctx: &mut Ctx<'_, '_, Quartz>, (this, volume): (ComObject, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(graph(ctx, "IBasicAudio::put_Volume", this.0)?.set_volume(volume.0.cast_signed())))
}

/// IBasicAudio::get_Volume。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: 音楽を読み込んでいなければ何も書かずに E_NOTIMPL、出力先が NULL なら E_POINTER。他は最後に頼まれた音量 (初めは 0) を書いて E_FAIL。最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn put_balance(ctx: &mut Ctx<'_, '_, Quartz>, (this, _balance): (ComObject, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(graph(ctx, "IBasicAudio::put_Balance", this.0)?.balance()))
}

/// IBasicAudio::get_Balance。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `End`
/// - 後: [`Graph::balance`] の答え。何も書かず、最後のエラーは変えない @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_balance(ctx: &mut Ctx<'_, '_, Quartz>, (this, _out): (ComObject, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(graph(ctx, "IBasicAudio::get_Balance", this.0)?.balance()))
}
