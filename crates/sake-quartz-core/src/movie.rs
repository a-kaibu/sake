//! ゲストの quartz.dll (guest/crt/quartz/movie.h) が呼ぶ、動画の復号の口。
//!
//! 復号の途中は [`Stream`] が持ち、ここはゲストのメモリとの受け渡しだけをする。呼ぶのは sake の quartz.dll だけなので、知らない番号は
//! 互換層の状態の誤りになる。

pub mod output;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{DataLength, MovieNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::QuartzCase;
use crate::stream::{Moment, Progress, Stream, Unplayable};

/// 開いている動画。番号は 1 から。
#[derive(Debug, Default, Save)]
pub struct Movies {
    /// 番号ごとの流れ。
    pub streams: BTreeMap<u32, Stream>,
    /// 最後に開いた番号。
    pub last: u32,
}

/// 方法の借りる状態。
pub struct View<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 開いている動画。
    pub movies: &'a mut Movies,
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

/// 互換層の状態の誤り。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 番号 `id` の動画。
fn stream(movies: &mut Movies, id: MovieNumber) -> Result<&mut Stream, Halt> {
    movies.streams.get_mut(&id.0).ok_or(broken("開いていない動画の番号"))
}

/// 流せない動画で止まる。
fn refused(why: Unplayable) -> Halt {
    let case = match why {
        Unplayable::Broken => QuartzCase::BrokenMovie,
        Unplayable::Absent => QuartzCase::AbsentStream,
        Unplayable::Shape => QuartzCase::MovieShape,
        Unplayable::Untimed => QuartzCase::UntimedMovie,
        Unplayable::Unexamined => return broken("頭を調べ終える前に流した動画"),
    };
    Halt::Refused(case.into())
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
fn chunk(guest: &mut Guest<'_>, data: Va, size: DataLength) -> Result<Vec<u8>, Halt> {
    let len = usize::try_from(size.0).map_err(|_| broken("動画の塊の大きさ"))?;
    guest.read_vec(data, len)
}

/// `MpegOpen()`: 新しい動画の番号。
///
/// # Errors
///
/// 番号が 32 ビットを越えれば互換層の状態の誤り。
///
/// # 契約
/// - 後: 0 でない、開いているどの動画とも違う番号 @test(each_movie_has_its_own_number) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn open(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    let movies = view.movies;
    movies.last = following(movies.last).ok_or(broken("動画の番号があふれた"))?;
    movies.streams.insert(movies.last, Stream::default());
    Ok(Answer::new(movies.last))
}

/// `MpegClose(stream)`: 動画を捨てる。
///
/// # Errors
///
/// 開いていない番号は互換層の状態の誤り。
///
/// # 契約
/// - 後: 番号 `id` の動画は無い @test(each_movie_has_its_own_number) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn close(view: View<'_>, (id,): (MovieNumber,)) -> Result<Answer, Halt> {
    view.movies.streams.remove(&id.0).ok_or(broken("開いていない動画の番号"))?;
    Ok(Answer::new(0))
}

/// `MpegFeed(stream, data, size)`: ストリームの続きを渡す。
///
/// # Errors
///
/// 壊れた動画は拒み、読めない番地は access violation。
///
/// # 契約
/// - 後: 続きを復号器へ渡す @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn feed(mut view: View<'_>, (id, data, size): (MovieNumber, Va, DataLength)) -> Result<Answer, Halt> {
    let bytes = chunk(&mut view.guest, data, size)?;
    stream(view.movies, id)?.feed(&bytes).map_err(refused)?;
    Ok(Answer::new(0))
}

/// `MpegEnd(stream)`: 全てを渡し終えた。
///
/// # Errors
///
/// 壊れた動画は拒む。
///
/// # 契約
/// - 後: 足りない復号は終わりになる @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn end(view: View<'_>, (id,): (MovieNumber,)) -> Result<Answer, Halt> {
    stream(view.movies, id)?.end().map_err(refused)?;
    Ok(Answer::new(0))
}

/// `MpegTail(stream, data, size)`: ファイルの終わりの塊を渡す。
///
/// # Errors
///
/// 壊れた動画は拒み、読めない番地は access violation。
///
/// # 契約
/// - 後: 長さが決まる @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn tail(mut view: View<'_>, (id, data, size): (MovieNumber, Va, DataLength)) -> Result<Answer, Halt> {
    let bytes = chunk(&mut view.guest, data, size)?;
    stream(view.movies, id)?.tail(&bytes).map_err(refused)?;
    Ok(Answer::new(0))
}

/// `MpegRewind(stream)`: 流れの初めへ戻す。
///
/// # Errors
///
/// 開いていない番号は互換層の状態の誤り。
///
/// # 契約
/// - 後: 何も渡していない動画と同じで、長さだけが残る @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn rewind(view: View<'_>, (id,): (MovieNumber,)) -> Result<Answer, Halt> {
    stream(view.movies, id)?.rewind().map_err(refused)?;
    Ok(Answer::new(0))
}

/// `MpegFacts(stream, facts)`: 頭から分かることを書く。
///
/// # Errors
///
/// 開いていない番号は互換層の状態の誤り、書けない番地は access violation。
///
/// # 契約
/// - 後: guest/crt/quartz/movie.h の FACTS の、並びの頭までの中身 @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn facts(mut view: View<'_>, (id, out): (MovieNumber, Va)) -> Result<Answer, Halt> {
    let facts = stream(view.movies, id)?.facts().map_err(refused)?;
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
    let size = u32::try_from(header.len()).ok().filter(|_| header.len() <= HEADER_ROOM).ok_or(broken("映像の並びの頭の大きさ"))?;
    bytes.extend(size.to_le_bytes());
    bytes.extend_from_slice(header);
    view.guest.write(out, &bytes)?;
    Ok(Answer::new(0))
}

/// `MpegFull(stream)`: 続きを読まずに待ってよいか。
///
/// # Errors
///
/// 開いていない番号は互換層の状態の誤り。
///
/// # 契約
/// - 後: 復号器の溜まりが足りていれば 1、他は 0 @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn full(view: View<'_>, (id,): (MovieNumber,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(stream(view.movies, id)?.full())))
}
