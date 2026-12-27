//! 動画のグラフの、続けて渡される MPEG-1 のシステムストリームの復号: 分けて、絵と音の標本と、その時刻を出す。
//!
//! 流れ (ピンの約束・スレッド・待ち) はゲストの quartz.dll (guest/crt/quartz/) が持ち、ここは渡された分から出せるものだけを答える。
//! 値は Windows 実機 (guest/dsmovie.ja-golden・dstimes.ja-golden) で測った。ゲストのメモリには触れない。
//!
//! 使い方の順は型で決まる: まず頭と終わりの塊を渡して [`Facts`] を決め ([`Stage::Examined`])、流れの初めへ戻してから
//! ([`Stage::Known`]) 絵と音を取り出す。

mod feeding;
mod tracks;
use self::tracks::Track;
use sake_save::Save;
use std::collections::VecDeque;
use std::rc::Rc;

use sake_mpeg1::{Audio, Broken, Channels, Frame, Splitter, Ticks, Video};

use sake_raster::division::floor_div;

/// 映像の、読まずに溜めておくバイト数。
const PICTURES_AHEAD: usize = 0x4_0000;
/// 音の、読まずに溜めておくバイト数 (384 kbit/s で半秒より長い)。
const SOUNDS_AHEAD: usize = 0x8000;
/// 長さを知るために終わりから読む、流れの速さの単位 (毎秒 50 バイト) ごとのバイト数。1.5 秒の分。
const TAIL_BYTES: u32 = 75;
/// 絵の速さの符号 1〜7 の、一枚の時間。
const PERIODS: [i64; 7] = [417_083, 416_666, 400_000, 333_667, 333_333, 200_000, 166_833];
/// 並びの終わりの符号。
const SEQUENCE_END: [u8; 4] = [0, 0, 1, 0xb7];
/// 1 秒。
const SECOND: i64 = 10_000_000;

/// 流せない動画の理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unplayable {
    /// 壊れている。
    Broken,
    /// システムヘッダにある映像か音が、中身に無い。
    Absent,
    /// 正方形でない画素か、一秒 60 枚。
    Shape,
    /// 時刻の書かれていない映像か音。
    Untimed,
    /// 頭を調べ終える前に流した。
    Unexamined,
}

impl From<Broken> for Unplayable {
    /// 壊れた流れ。
    ///
    /// # 契約
    /// - 後: `Unplayable::Broken` @test(what_windows_was_not_asked_is_refused)
    fn from(_: Broken) -> Unplayable {
        Unplayable::Broken
    }
}

/// 復号の進み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress<T> {
    /// 続きが要る。
    Wants,
    /// 一つ出せた。
    Made(T),
    /// 流れの終わり。
    Over,
    /// 絵を残したままの流れの終わり。並びの終わりの符号の無い映像の、最後の二枚が残る。
    Cut,
}

/// 100 ナノ秒を単位とする流れの時刻 (REFERENCE_TIME)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Moment(pub i64);

impl Moment {
    /// 90 kHz の時刻 `at` の、`origin` からの流れの時刻。
    ///
    /// # 契約
    /// - 拒む: 差が 64 ビットの 100 ナノ秒に収まらなければ `None`
    /// - 後: 差の 1000/9 倍に 500/9 を足して切り捨てた値 @kani(quartz_movie_moments) @test(times_are_the_measured_ones)
    fn between(origin: Ticks, at: Ticks) -> Option<Moment> {
        let ticks = i64::try_from(at.count()).ok()?.checked_sub(i64::try_from(origin.count()).ok()?)?;
        Some(Moment(floor_div(ticks.checked_mul(1_000)?.checked_add(500)?, 9)))
    }
}

/// 映像の形。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pictures {
    /// 幅 (画素)。
    #[save(1)]
    pub width: u16,
    /// 高さ (画素)。
    #[save(2)]
    pub height: u16,
    /// 並びの頭に書かれた、一秒のビット数。
    #[save(3)]
    pub bit_rate: u32,
    /// 最初の絵の組の頭の時刻の符号。
    #[save(4)]
    pub time_code: u32,
    /// 一枚の時間。
    #[save(5)]
    pub period: Moment,
    /// 並びの頭のバイトの並び。
    #[save(6)]
    pub header: Vec<u8>,
}

/// 音の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sounds {
    /// 標本の速さ (Hz)。
    #[save(1)]
    pub rate: u32,
    /// 並びの数 (1 か 2)。
    #[save(2)]
    pub channels: u16,
}

/// 頭と終わりの塊から分かること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Facts {
    /// 映像の形。無ければ `None`。
    #[save(1)]
    pub pictures: Option<Pictures>,
    /// 音の形。無ければ `None`。
    #[save(2)]
    pub sounds: Option<Sounds>,
    /// 長さを知るために読む、終わりの塊のバイト数。
    #[save(3)]
    pub tail: u32,
    /// 全体の長さ。終わりの塊を渡すまでは 0。
    #[save(4)]
    pub length: Moment,
    /// 流れの時刻 0 の、書かれた時刻。
    #[save(5)]
    origin: Ticks,
}

/// 頭と終わりの塊を調べている途中。
#[derive(Clone, Debug, Default, Save)]
struct Heads {
    /// 映像に最初に書かれた時刻。
    #[save(1)]
    picture: Option<Ticks>,
    /// 音に最初に書かれた時刻。
    #[save(2)]
    sound: Option<Ticks>,
    /// 終わりの塊を分けるもの。
    #[save(3)]
    tail: Option<Splitter>,
}

/// 動画の使い方の段。
#[derive(Clone, Debug, Save)]
enum Stage {
    /// 頭と終わりの塊を調べている。
    #[save(1)]
    Examined(#[save(1)] Heads),
    /// 分かったことが決まり、流している。
    #[save(2)]
    Known(#[save(1)] Facts),
}

/// 一つの動画の復号。
#[derive(Clone, Debug, Save)]
pub struct Stream {
    #[save(1)]
    stage: Stage,
    #[save(2)]
    going: Going,
}

/// 復号した絵と、見せる時刻。
#[derive(Clone, Debug, Save)]
struct Shown {
    #[save(1)]
    frame: Rc<Frame>,
    #[save(2)]
    from: Moment,
}

/// 流れの初めからの復号の途中。
#[derive(Clone, Debug, Save)]
struct Going {
    #[save(1)]
    splitter: Splitter,
    #[save(2)]
    video: Track<Video>,
    #[save(3)]
    audio: Track<Audio>,
    /// 全てが渡されたか。
    #[save(4)]
    ended: bool,
    /// 終わりの符号だけの組が来たか。
    #[save(5)]
    lone_end: bool,
    /// 最後に復号した絵。
    #[save(6)]
    shown: Option<Shown>,
    /// 復号して、まだ渡していない PCM。
    #[save(7)]
    ready: VecDeque<u8>,
    /// 最初の音の時刻。無音を足した後は `None`。
    #[save(8)]
    quiet: Option<Ticks>,
}

impl Default for Going {
    /// 何も渡していない流れ。
    ///
    /// # 契約
    /// - 後: 絵も音も無い @test(a_stream_in_pieces_gives_every_picture_and_sample)
    fn default() -> Going {
        Going { splitter: Splitter::default(), video: Track::Waiting(Vec::new()), audio: Track::Waiting(Vec::new()), ended: false, lone_end: false, shown: None, ready: VecDeque::new(), quiet: None }
    }
}

/// 並びの数。
///
/// # 契約
/// - 後: 1 か 2 @test(facts_are_ready_when_both_headers_are)
const fn count_of(channels: Channels) -> u16 {
    match channels {
        Channels::One => 1,
        Channels::Two => 2,
    }
}

/// 開いた映像と音の復号器の、まだ読んでいないバイト数 (開いていなければ `None`) が、続きを読まずに待つのに足りるか。
///
/// # 契約
/// - 後: 一つは開いていて、開いた全ての復号器に決めた量より多く溜まっている @kani(quartz_movie_enough)
fn enough(pictures: Option<usize>, sounds: Option<usize>) -> bool {
    (pictures.is_some() || sounds.is_some()) && pictures.is_none_or(|unread| unread > PICTURES_AHEAD) && sounds.is_none_or(|unread| unread > SOUNDS_AHEAD)
}

/// 一枚 `bytes` バイトの絵を `period` ごとに流す、一秒のビット数。
///
/// # 契約
/// - 拒む: 一枚の時間が正でないか、答えが 32 ビットに収まらなければ `None`
/// - 後: 四捨五入したビット数 @kani(quartz_movie_bit_rate) @test(bit_rates_are_the_measured_ones)
#[must_use]
pub fn bit_rate(bytes: u32, period: Moment) -> Option<u32> {
    let period = u64::try_from(period.0).ok().filter(|period| *period != 0)?;
    let bits = u64::from(bytes).checked_mul(80_000_000)?;
    u32::try_from(bits.checked_add(period / 2)?.checked_div(period)?).ok()
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
