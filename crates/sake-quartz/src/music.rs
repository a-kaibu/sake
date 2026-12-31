//! フィルタグラフが鳴らす MIDI の音楽: IGraphBuilder の RenderFile、IMediaControl の再生・一時停止・停止、IMediaEvent の終わりの待ち、
//! IBasicAudio の音量。
//!
//! 規則は Windows 実機 (guest/graphmidi.golden、docs/measured/quartz.md)。音の合成はホストの仕事で、ここはファイルと鳴らし始める所を
//! ホストへ渡し ([`Sound::Music`])、ゲストに見える終わりの時刻と状態だけを仮想の時計で持つ ([`super::playback`])。
//! 実機の MIDI の出力は音量を受け付けない (E_FAIL) が、頼まれた値は覚えて答えるので、ホストへ音量は渡さない。

mod loading;
pub(super) use self::loading::settled;

use kome::IoId;

use sake::end::End;
use sake::win::api::unsupported;
use sake_quartz_core::cases::QuartzCase;
use sake::win::ctx::Ctx;

use sake_quartz_core::graph::Graph;
use super::Quartz;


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
