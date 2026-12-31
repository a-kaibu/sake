//! ゲストの quartz.dll (guest/crt/quartz/movie.h) が呼ぶ、音楽だけのフィルタグラフを作る口。動画の復号の口は
//! [`sake_quartz_core::movie`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;

use super::Quartz;

/// `MusicGraphOn(noticed)`: 出来事が列にある間、ゲストのイベント `noticed` を立てる音楽のグラフ。
///
/// # 契約
/// - 拒む: COM の区画を作れないか、`noticed` がイベントでなければ `End`
/// - 後: 参照 1 の新しいグラフの IGraphBuilder @test(sake::guests graphevent::the_default_host_matches_windows)
pub(super) fn music_graph_on(ctx: &mut Ctx<'_, '_, Quartz>, (noticed,): (Handle,)) -> Result<Reply, End> {
    let graph = super::graph::music_builder(ctx)?;
    super::events::attach(ctx, "MusicGraphOn", graph, noticed)?;
    Ok(Reply::Return(graph))
}

/// `MusicGraph()`: 出来事のイベントを持たない (古い版の sake の quartz.dll が呼ぶ形) MIDI の音楽だけを鳴らす、互換層のフィルタグラフの IGraphBuilder。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End`
/// - 後: 参照 1 の新しいグラフ @test(sake::guests graphmidi::the_default_host_matches_windows)
pub(super) fn music_graph(ctx: &mut Ctx<'_, '_, Quartz>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(super::graph::music_builder(ctx)?))
}
