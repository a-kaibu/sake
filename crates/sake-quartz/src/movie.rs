//! ゲストの quartz.dll (guest/crt/quartz/movie.h) が呼ぶ、動画の復号の口。
//!
//! 復号の途中は [`Stream`] が持ち、ここはゲストのメモリとの受け渡しだけをする。呼ぶのは sake の quartz.dll だけなので、知らない番号は
//! 互換層の状態の誤りになる。

mod output;
pub(super) use self::output::{mpeg_decode, mpeg_draw, mpeg_sound, mpeg_bit_rate};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;


use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake_quartz_core::cases::QuartzCase;
use sake::win::args::{DataLength, MovieNumber};
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::{Reply, state};

use super::Quartz;
use sake_quartz_core::stream::{Moment, Progress, Stream, Unplayable};

/// 開いている動画。番号は 1 から。
#[derive(Debug, Default, Save)]
pub(super) struct Movies {
    streams: BTreeMap<u32, Stream>,
    last: u32,
}

/// 復号の続きが要る ([`Progress::Wants`])。
const WANTS_MORE: u32 = 0;
/// 一つ出せた ([`Progress::Made`])。
const MADE_ONE: u32 = 1;
/// 流れの終わり ([`Progress::Over`])。
const AT_END: u32 = 2;
/// 絵を残したままの流れの終わり ([`Progress::Cut`])。
const AT_CUT: u32 = 3;
/// 映像の並びの頭を写す所の大きさ (12 バイトと二つの行列)。
const HEADER_ROOM: usize = 140;

/// 番号 `id` の動画。
#[flux_rs::spec(fn(&mut Ctx<Quartz>, MovieNumber) -> Result<&mut Stream, End>)]
fn stream<'a>(ctx: &'a mut Ctx<'_, '_, Quartz>, id: MovieNumber) -> Result<&'a mut Stream, End> {
    ctx.dll_mut().movies.streams.get_mut(&id.0).ok_or(state("開いていない動画の番号"))
}

/// 流せない動画で止まる。
fn refused(why: Unplayable) -> End {
    let case = match why {
        Unplayable::Broken => QuartzCase::BrokenMovie,
        Unplayable::Absent => QuartzCase::AbsentStream,
        Unplayable::Shape => QuartzCase::MovieShape,
        Unplayable::Untimed => QuartzCase::UntimedMovie,
        Unplayable::Unexamined => return state("頭を調べ終える前に流した動画"),
    };
    unsupported("IGraphBuilder::Render", case)
}

/// 復号の進み `progress` の出せたもの。
///
/// # 契約
/// - 拒む: 出せなかった理由の、ゲストへの答え (続きが要れば 0、終わりなら 2、絵を残したままの終わりなら 3)
/// - 後: 出せたもの (ゲストへの答えは 1) @kani(quartz_movie_answers)
fn made<T>(progress: Progress<T>) -> Result<T, u32> {
    match progress {
        Progress::Made(value) => Ok(value),
        Progress::Wants => Err(WANTS_MORE),
        Progress::Over => Err(AT_END),
        Progress::Cut => Err(AT_CUT),
    }
}

/// 最後に開いた動画の番号 `last` (初めは 0) の次の番号。
///
/// # 契約
/// - 拒む: 32 ビットを越えれば `None`
/// - 後: 0 でない、`last` より大きい番号 @kani(quartz_movie_numbers)
#[flux_rs::spec(fn(last: u32) -> Option<u32{next: next > last}>)]
const fn following(last: u32) -> Option<u32> {
    last.checked_add(1)
}

/// ゲストの番地 `data` からの、動画の塊 `size` バイト。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 塊の中身。読めない番地は access violation の答え @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読む途中の kome の失敗
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Va, DataLength) -> Result<Result<Vec<u8>, Reply>, End>)]
fn chunk(ctx: &mut Ctx<'_, '_, Quartz>, data: Va, size: DataLength) -> Result<Result<Vec<u8>, Reply>, End> {
    let len = usize::try_from(size.0).map_err(|_| state("動画の塊の大きさ"))?;
    let read = sake::win::env::abi::read_vec(ctx.process(), ctx.env(), data, len);
    sake::win::env::abi::Guest::or_raise(read, ctx.at())
}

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

/// `MpegOpen()`: 新しい動画の番号。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを越えれば互換層の状態の誤り
/// - 後: 0 でない、開いているどの動画とも違う番号 @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 番号を進めた後では止まらない
#[flux_rs::spec(fn(&mut Ctx<Quartz>, ()) -> Result<Reply, End>)]
pub(super) fn mpeg_open(ctx: &mut Ctx<'_, '_, Quartz>, (): ()) -> Result<Reply, End> {
    let movies = &mut ctx.dll_mut().movies;
    movies.last = following(movies.last).ok_or(state("動画の番号があふれた"))?;
    movies.streams.insert(movies.last, Stream::default());
    Ok(Reply::Return(movies.last))
}

/// `MpegClose(stream)`: 動画を捨てる。
///
/// # 契約
/// - 拒む: 開いていない番号は互換層の状態の誤り
/// - 後: 番号 `id` の動画は無い @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber,)) -> Result<Reply, End>)]
pub(super) fn mpeg_close(ctx: &mut Ctx<'_, '_, Quartz>, (id,): (MovieNumber,)) -> Result<Reply, End> {
    ctx.dll_mut().movies.streams.remove(&id.0).ok_or(state("開いていない動画の番号"))?;
    Ok(Reply::Return(0))
}

/// `MpegFeed(stream, data, size)`: ストリームの続きを渡す。
///
/// # 契約
/// - 拒む: 壊れた動画は `Unsupported`
/// - 後: 続きを復号器へ渡す。読めない番地は access violation @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 渡す途中で壊れた組に当たる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn mpeg_feed(ctx: &mut Ctx<'_, '_, Quartz>, (id, data, size): (MovieNumber, Va, DataLength)) -> Result<Reply, End> {
    let bytes = match chunk(ctx, data, size)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    stream(ctx, id)?.feed(&bytes).map_err(refused)?;
    Ok(Reply::Return(0))
}

/// `MpegEnd(stream)`: 全てを渡し終えた。
///
/// # 契約
/// - 拒む: 壊れた動画は `Unsupported`
/// - 後: 足りない復号は終わりになる @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後の組が壊れている
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber,)) -> Result<Reply, End>)]
pub(super) fn mpeg_end(ctx: &mut Ctx<'_, '_, Quartz>, (id,): (MovieNumber,)) -> Result<Reply, End> {
    stream(ctx, id)?.end().map_err(refused)?;
    Ok(Reply::Return(0))
}

/// `MpegTail(stream, data, size)`: ファイルの終わりの塊を渡す。
///
/// # 契約
/// - 拒む: 壊れた動画は `Unsupported`
/// - 後: 長さが決まる。読めない番地は access violation @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 壊れた組に当たる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn mpeg_tail(ctx: &mut Ctx<'_, '_, Quartz>, (id, data, size): (MovieNumber, Va, DataLength)) -> Result<Reply, End> {
    let bytes = match chunk(ctx, data, size)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    stream(ctx, id)?.tail(&bytes).map_err(refused)?;
    Ok(Reply::Return(0))
}

/// `MpegRewind(stream)`: 流れの初めへ戻す。
///
/// # 契約
/// - 拒む: 開いていない番号は互換層の状態の誤り
/// - 後: 何も渡していない動画と同じで、長さだけが残る @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber,)) -> Result<Reply, End>)]
pub(super) fn mpeg_rewind(ctx: &mut Ctx<'_, '_, Quartz>, (id,): (MovieNumber,)) -> Result<Reply, End> {
    stream(ctx, id)?.rewind().map_err(refused)?;
    Ok(Reply::Return(0))
}

/// `MpegFacts(stream, facts)`: 頭から分かることを書く。
///
/// # 契約
/// - 拒む: 開いていない番号は互換層の状態の誤り
/// - 後: guest/crt/quartz/movie.h の FACTS の、並びの頭までの中身。書けない番地は access violation @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber, Va)) -> Result<Reply, End>)]
pub(super) fn mpeg_facts(ctx: &mut Ctx<'_, '_, Quartz>, (id, out): (MovieNumber, Va)) -> Result<Reply, End> {
    let facts = stream(ctx, id)?.facts().map_err(refused)?;
    let (pictures, sounds) = (facts.as_ref().and_then(|facts| facts.pictures.as_ref()), facts.as_ref().and_then(|facts| facts.sounds));
    let words = [
        u32::from(facts.is_some()),
        u32::from(pictures.is_some()),
        pictures.map(|pictures| u32::from(pictures.width)).absent(Absent::NotFound, 0),
        pictures.map(|pictures| u32::from(pictures.height)).absent(Absent::NotFound, 0),
        pictures.map(|pictures| pictures.bit_rate).absent(Absent::NotFound, 0),
        pictures.map(|pictures| pictures.time_code).absent(Absent::NotFound, 0),
        u32::from(sounds.is_some()),
        sounds.map(|sounds| sounds.rate).absent(Absent::NotFound, 0),
        sounds.map(|sounds| u32::from(sounds.channels)).absent(Absent::NotFound, 0),
        facts.as_ref().map(|facts| facts.tail).absent(Absent::NotFound, 0),
    ];
    let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let moments = [pictures.map(|pictures| pictures.period).absent(Absent::NotFound, Moment(0)), facts.as_ref().map(|facts| facts.length).absent(Absent::NotFound, Moment(0))];
    bytes.extend(moments.into_iter().flat_map(|moment| moment.0.to_le_bytes()));
    let header = pictures.map(|pictures| pictures.header.as_slice()).absent(Absent::NotFound, &[][..]);
    let size = u32::try_from(header.len()).ok().filter(|_| header.len() <= HEADER_ROOM).ok_or(state("映像の並びの頭の大きさ"))?;
    bytes.extend(size.to_le_bytes());
    bytes.extend_from_slice(header);
    Ok(match ctx.write_or_raise(out, &bytes)? {
        Ok(()) => Reply::Return(0),
        Err(reply) => reply,
    })
}

/// `MpegFull(stream)`: 続きを読まずに待ってよいか。
///
/// # 契約
/// - 拒む: 開いていない番号は互換層の状態の誤り
/// - 後: 復号器の溜まりが足りていれば 1、他は 0 @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber,)) -> Result<Reply, End>)]
pub(super) fn mpeg_full(ctx: &mut Ctx<'_, '_, Quartz>, (id,): (MovieNumber,)) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(stream(ctx, id)?.full())))
}

#[cfg(kani)]
mod proofs;
