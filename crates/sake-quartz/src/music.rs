//! フィルタグラフが鳴らす MIDI の音楽: IGraphBuilder の RenderFile、IMediaControl の再生・一時停止・停止、IMediaEvent の終わりの待ち、
//! IBasicAudio の音量。
//!
//! 規則は Windows 実機 (guest/graphmidi.golden、docs/measured/quartz.md)。音の合成はホストの仕事で、ここはファイルと鳴らし始める所を
//! ホストへ渡し ([`Sound::Music`])、ゲストに見える終わりの時刻と状態だけを仮想の時計で持つ ([`super::playback`])。
//! 実機の MIDI の出力は音量を受け付けない (E_FAIL) が、頼まれた値は覚えて答えるので、ホストへ音量は渡さない。

mod control;
pub(super) use self::control::{run, pause, stop, wait_for_completion, Waiting, woken};
mod loading;
use self::loading::{cleared, started, loaded};
pub(super) use self::loading::{render_file, settled};

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{Duration, IoId};

use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::unsupported;
use sake_quartz_core::cases::QuartzCase;
use sake::win::ctx::Ctx;

use sake_quartz_core::playback::Left;
use super::events;
use sake_quartz_core::graph::Graph;
use super::Quartz;

/// S_FALSE (再生と一時停止を始めたが、まだ済んでいない)。
const S_FALSE: u32 = 1;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_ABORT (期限までに終わらなかった)。
const E_ABORT: u32 = 0x8000_4004;
/// VFW_E_NOT_FOUND。
pub(super) const VFW_E_NOT_FOUND: u32 = 0x8004_0216;
/// VFW_E_WRONG_STATE。
const VFW_E_WRONG_STATE: u32 = 0x8004_0227;
/// 空のファイルの答え (実機で測った値)。
const UNKNOWN_FILE: u32 = 0x8004_0265;
/// MIDI の見出しで始まる壊れたファイルの答え (Windows 11 で測った値)。
const BROKEN_FILE: u32 = 0x8004_0266;
/// 終わりの待ちが列を覗く間隔 (10 ミリ秒)。これより長い待ちだけが覗く。
const PEEK: Duration = Duration::from_nanos(10_000_000);

/// 読み込んだ音楽と、読み込み中のファイル。
#[derive(Debug, Default, Save)]
pub(super) struct Songs {
    /// 音楽のファイルの中身 (流れごと)。
    files: BTreeMap<SoundStream, Vec<u8>>,
    /// 読み込み中のファイルを頼んだフィルタグラフのポインタ (要求の番号ごと、[`super::READS`])。
    reads: BTreeMap<IoId, u32>,
    /// 作った流れの数。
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
