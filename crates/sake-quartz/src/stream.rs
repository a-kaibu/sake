//! 動画のグラフの、続けて渡される MPEG-1 のシステムストリームの復号: 分けて、絵と音の標本と、その時刻を出す。
//!
//! 流れ (ピンの約束・スレッド・待ち) はゲストの quartz.dll (guest/crt/quartz/) が持ち、ここは渡された分から出せるものだけを答える。
//! 値は Windows 実機 (guest/dsmovie.ja-golden・dstimes.ja-golden) で測った。ゲストのメモリには触れない。
//!
//! 使い方の順は型で決まる: まず頭と終わりの塊を渡して [`Facts`] を決め ([`Stage::Examined`])、流れの初めへ戻してから
//! ([`Stage::Known`]) 絵と音を取り出す。

use sake_save::Save;
use std::collections::VecDeque;
use std::rc::Rc;

use sake_mpeg1::{Audio, Broken, Channels, Frame, Payload, Splitter, Ticks, Video, last_shown, sound_end};

use sake::win::division::floor_div;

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
pub(super) enum Unplayable {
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
pub(super) enum Progress<T> {
    /// 続きが要る。
    Wants,
    /// 一つ出せた。
    Made(T),
    /// 流れの終わり。
    Over,
    /// 絵を残したままの流れの終わり。並びの終わりの符号の無い映像の、最後の二枚が残る。
    Cut,
}

/// 組を続けて渡す、要素ストリームの復号器。
trait Decoder: Sized {
    /// 組 `payloads` で始まる流れの復号器。頭のヘッダがまだ揃わなければ [`Broken::Cut`]。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが揃わないか壊れていれば [`Broken`]
    /// - 後: 渡した組から復号できる @test(facts_are_ready_when_both_headers_are)
    fn open(payloads: &[Payload]) -> Result<Self, Broken>;

    /// 続きの組を渡す。
    ///
    /// # 契約
    /// - 後: 続きを復号できる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, &Payload))]
    fn more(&mut self, payload: &Payload);
}

impl Decoder for Video {
    /// # 契約
    /// - 拒む: 頭のヘッダが揃わないか壊れていれば [`Broken`]
    /// - 後: 組の時刻を覚えた復号器 @test(times_are_the_measured_ones)
    fn open(payloads: &[Payload]) -> Result<Video, Broken> {
        Video::timed(payloads)
    }

    /// # 契約
    /// - 後: 続きを復号できる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Video, &Payload))]
    fn more(&mut self, payload: &Payload) {
        self.feed(payload);
    }
}

impl Decoder for Audio {
    /// # 契約
    /// - 拒む: 頭のヘッダが揃わないか壊れていれば [`Broken`]
    /// - 後: 組の中身をつないだ復号器 @test(a_stream_in_pieces_gives_every_picture_and_sample)
    fn open(payloads: &[Payload]) -> Result<Audio, Broken> {
        Audio::open(payloads.iter().flat_map(|payload| payload.data.iter().copied()).collect())
    }

    /// # 契約
    /// - 後: 続きを復号できる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Audio, &Payload))]
    fn more(&mut self, payload: &Payload) {
        self.feed(&payload.data);
    }
}

/// 映像か音の要素ストリームの復号。
#[derive(Clone, Debug, Save)]
enum Track<D> {
    /// 頭のヘッダが揃うまで溜めた組。
    #[save(1)]
    Waiting(#[save(1)] Vec<Payload>),
    /// 復号している。
    #[save(2)]
    Open(#[save(1)] D),
}

impl<D: Decoder> Track<D> {
    /// 続きの組 `payload` を、開いていれば渡し、まだなら溜めて開いてみる。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが壊れていれば [`Broken`]
    /// - 後: 頭のヘッダが揃えば `Open` @test(facts_are_ready_when_both_headers_are)
    /// - 変える: self
    /// - 失敗: 変えうる self — 組を溜めた後で開けない
    fn put(&mut self, payload: Payload) -> Result<(), Broken> {
        match self {
            Track::Open(decoder) => decoder.more(&payload),
            Track::Waiting(waiting) => {
                waiting.push(payload);
                match D::open(waiting) {
                    Ok(decoder) => *self = Track::Open(decoder),
                    Err(Broken::Cut) => {}
                    Err(broken) => return Err(broken),
                }
            }
        }
        Ok(())
    }

    /// 開いた復号器。
    ///
    /// # 契約
    /// - 拒む: まだ開いていなければ `None`
    /// - 後: 復号器 @test(facts_are_ready_when_both_headers_are)
    const fn opened(&self) -> Option<&D> {
        match self {
            Track::Open(decoder) => Some(decoder),
            Track::Waiting(_) => None,
        }
    }
}

/// 100 ナノ秒を単位とする流れの時刻 (REFERENCE_TIME)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub(super) struct Moment(pub(super) i64);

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
pub(super) struct Pictures {
    /// 幅と高さ (画素)。
    #[save(1)]
    pub(super) width: u16,
    #[save(2)]
    pub(super) height: u16,
    /// 並びの頭に書かれた、一秒のビット数。
    #[save(3)]
    pub(super) bit_rate: u32,
    /// 最初の絵の組の頭の時刻の符号。
    #[save(4)]
    pub(super) time_code: u32,
    /// 一枚の時間。
    #[save(5)]
    pub(super) period: Moment,
    /// 並びの頭のバイトの並び。
    #[save(6)]
    pub(super) header: Vec<u8>,
}

/// 音の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Sounds {
    /// 標本の速さ (Hz)。
    #[save(1)]
    pub(super) rate: u32,
    /// 並びの数 (1 か 2)。
    #[save(2)]
    pub(super) channels: u16,
}

/// 頭と終わりの塊から分かること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Facts {
    /// 映像の形。無ければ `None`。
    #[save(1)]
    pub(super) pictures: Option<Pictures>,
    /// 音の形。無ければ `None`。
    #[save(2)]
    pub(super) sounds: Option<Sounds>,
    /// 長さを知るために読む、終わりの塊のバイト数。
    #[save(3)]
    pub(super) tail: u32,
    /// 全体の長さ。終わりの塊を渡すまでは 0。
    #[save(4)]
    pub(super) length: Moment,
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
pub(super) struct Stream {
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

impl Default for Stream {
    /// 調べ始める動画。
    ///
    /// # 契約
    /// - 後: 何も渡していない @test(facts_are_ready_when_both_headers_are)
    fn default() -> Stream {
        Stream { stage: Stage::Examined(Heads::default()), going: Going::default() }
    }
}

impl Stream {
    /// 続きの `data` を渡す。
    ///
    /// # 契約
    /// - 拒む: MPEG-1 のシステムストリームでないか、組か頭のヘッダが壊れていれば [`Unplayable::Broken`]
    /// - 後: 終わりまで来た組の中身が、映像と音の復号に渡る @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた組の手前まで渡す
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Unplayable>)]
    pub(super) fn feed(&mut self, data: &[u8]) -> Result<(), Unplayable> {
        self.going.splitter.feed(data)?;
        self.hand_over()
    }

    /// 全てを渡し終えた。
    ///
    /// # 契約
    /// - 拒む: 途中で終わる最後の組が壊れていれば [`Unplayable::Broken`]
    /// - 後: この後の復号は、足りなければ終わりと答える @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 終わりにした後で、最後の組を渡せない
    pub(super) fn end(&mut self) -> Result<(), Unplayable> {
        self.going.ended = true;
        self.going.splitter.finish()?;
        self.hand_over()
    }

    /// 分けた組を復号器へ渡す。調べている間は、最初の時刻を覚える。
    ///
    /// 並びの終わりの符号だけの組は、復号器の絵を終わらせない (guest/dstimes.ja-golden の clip closed)。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが壊れていれば [`Unplayable::Broken`]
    /// - 後: 分ける側に溜まった組は無い @test(a_stream_in_pieces_gives_every_picture_and_sample) @test(a_lone_end_code_does_not_end_the_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 映像を渡した後で音を渡せない
    fn hand_over(&mut self) -> Result<(), Unplayable> {
        let Going { splitter, video, audio, lone_end, quiet, .. } = &mut self.going;
        let (pictures, sounds) = (splitter.take_video(), splitter.take_audio());
        let first = |payloads: &[Payload]| payloads.iter().find_map(|payload| payload.start);
        if let Stage::Examined(Heads { picture, sound, .. }) = &mut self.stage {
            *picture = picture.or(first(&pictures));
            *sound = sound.or(first(&sounds));
        }
        if matches!(audio, Track::Waiting(waiting) if waiting.is_empty()) {
            *quiet = first(&sounds);
        }
        for payload in pictures {
            if payload.data == SEQUENCE_END {
                *lone_end = true;
            } else {
                video.put(payload)?;
            }
        }
        for payload in sounds {
            audio.put(payload)?;
        }
        Ok(())
    }

    /// 復号器の溜まりが足りていて、続きを読まずに待ってよいか。
    ///
    /// # 契約
    /// - 後: 開いた全ての復号器に、決めた量より多く溜まっている @test(reading_goes_on_while_any_side_is_hungry)
    pub(super) fn full(&self) -> bool {
        enough(self.going.video.opened().map(Video::unread), self.going.audio.opened().map(Audio::unread))
    }

    /// 決まった、頭と終わりから分かること。
    ///
    /// # 契約
    /// - 拒む: まだ調べている間は [`Unplayable::Unexamined`]
    /// - 後: [`Stream::rewind`] が決めた値 @test(times_are_the_measured_ones)
    const fn known(&self) -> Result<&Facts, Unplayable> {
        match &self.stage {
            Stage::Known(facts) => Ok(facts),
            Stage::Examined(_) => Err(Unplayable::Unexamined),
        }
    }

    /// 次の絵を復号する。
    ///
    /// # 契約
    /// - 拒む: 絵が壊れているか、調べる途中か、最初の絵に時刻が無ければ [`Unplayable`]
    /// - 後: 復号できれば [`Stream::frame`] が次の絵になり、見せる時刻を返す。組に時刻の無い絵は、前の絵の一枚分の後 @test(times_are_the_measured_ones) @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた絵の手前まで進む
    pub(super) fn picture(&mut self) -> Result<Progress<Moment>, Unplayable> {
        let facts = self.known()?;
        let (origin, period) = (facts.origin, facts.pictures.as_ref().map_or(Moment(0), |pictures| pictures.period));
        let flow = &mut self.going;
        let made = match &mut flow.video {
            Track::Open(video) => video.next_picture()?,
            Track::Waiting(_) => None,
        };
        let Some(picture) = made else {
            let left = flow.lone_end || flow.video.opened().is_some_and(Video::leaves_pictures);
            return Ok(match (flow.ended, left) {
                (false, _) => Progress::Wants,
                (true, true) => Progress::Cut,
                (true, false) => Progress::Over,
            });
        };
        let from = match (picture.start, &flow.shown) {
            (Some(start), _) => Moment::between(origin, start),
            (None, Some(before)) => before.from.0.checked_add(period.0).map(Moment),
            (None, None) => None,
        }
        .ok_or(Unplayable::Untimed)?;
        flow.shown = Some(Shown { frame: picture.frame, from });
        Ok(Progress::Made(from))
    }

    /// 最後に復号した絵。
    ///
    /// # 契約
    /// - 拒む: まだ一つも復号していなければ `None`
    /// - 後: [`Stream::picture`] が最後に復号した絵 @test(a_stream_in_pieces_gives_every_picture_and_sample)
    pub(super) fn frame(&self) -> Option<&Frame> {
        self.going.shown.as_ref().map(|shown| &*shown.frame)
    }

    /// 次の PCM (16 ビット、二つの並びなら左・右の順) を、多くて `most` バイト。
    ///
    /// # 契約
    /// - 拒む: フレームが壊れているか、調べる途中なら [`Unplayable`]
    /// - 後: 流れの時刻 0 からの標本の続き。最初の音の時刻までは無音。`most` が 0 でなければ、出せたバイトは空でない @test(a_stream_in_pieces_gives_every_picture_and_sample) @test(the_sound_waits_for_its_time)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れたフレームの手前まで進む
    ///
    /// 篩型で絞らない: 長さはどの値でも (多くて出せるだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Progress<Vec<u8>>, Unplayable>)]
    pub(super) fn sound(&mut self, most: usize) -> Result<Progress<Vec<u8>>, Unplayable> {
        let origin = self.known()?.origin;
        let flow = &mut self.going;
        if let (Track::Open(audio), Some(start)) = (&flow.audio, flow.quiet.take()) {
            let header = audio.header();
            let Moment(late) = Moment::between(origin, start).ok_or(Unplayable::Untimed)?;
            let samples = late.checked_mul(i64::from(header.rate)).and_then(|count| usize::try_from(floor_div(count, SECOND)).ok()).ok_or(Unplayable::Untimed)?;
            flow.ready.extend(std::iter::repeat_n(0, samples.saturating_mul(usize::from(count_of(header.channels))).saturating_mul(2)));
        }
        if flow.ready.is_empty() {
            let made = match &mut flow.audio {
                Track::Open(audio) => audio.next_frame()?,
                Track::Waiting(_) => None,
            };
            let Some(samples) = made else { return Ok(if flow.ended { Progress::Over } else { Progress::Wants }) };
            flow.ready.extend(samples.into_iter().flat_map(i16::to_le_bytes));
        }
        let count = most.min(flow.ready.len());
        Ok(Progress::Made(flow.ready.drain(..count).collect()))
    }

    /// 映像の形。
    ///
    /// # 契約
    /// - 拒む: 画素が正方形でないか、一秒 60 枚なら [`Unplayable::Shape`]
    /// - 後: 並びの頭と最初の絵の組の頭の内容。どちらかがまだ無ければ `None` @test(facts_are_ready_when_both_headers_are)
    fn pictures(&self) -> Result<Option<Pictures>, Unplayable> {
        let Some(video) = self.going.video.opened() else { return Ok(None) };
        let Some(time_code) = video.group_time() else { return Ok(None) };
        let sequence = video.sequence();
        let code = usize::try_from(sequence.rate_code).ok().and_then(|code| code.checked_sub(1));
        let period = code.and_then(|code| PERIODS.get(code)).filter(|_| sequence.shape == 1).ok_or(Unplayable::Shape)?;
        Ok(Some(Pictures {
            width: sequence.size.width(),
            height: sequence.size.height(),
            bit_rate: sequence.bit_rate.saturating_mul(400),
            time_code,
            period: Moment(*period),
            header: sequence.header.clone(),
        }))
    }

    /// 音の形。
    ///
    /// # 契約
    /// - 拒む: 音の頭がまだ無ければ `None`
    /// - 後: 最初のフレームの速さと並びの数 @test(facts_are_ready_when_both_headers_are)
    fn sounds(&self) -> Option<Sounds> {
        self.going.audio.opened().map(|audio| Sounds { rate: audio.header().rate, channels: count_of(audio.header().channels) })
    }

    /// ファイルの終わりの塊の続き `data` を渡す。塊は組の途中から始まってよい。
    ///
    /// # 契約
    /// - 拒む: 組の頭が壊れていれば [`Unplayable::Broken`]。頭を調べ終えていれば [`Unplayable::Unexamined`]
    /// - 後: [`Facts::length`] に数える @test(the_length_is_the_measured_one)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた組の手前まで渡す
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Unplayable>)]
    pub(super) fn tail(&mut self, data: &[u8]) -> Result<(), Unplayable> {
        let Stage::Examined(heads) = &mut self.stage else { return Err(Unplayable::Unexamined) };
        heads.tail.get_or_insert_with(|| self.going.splitter.resumed()).feed(data)?;
        Ok(())
    }

    /// 流れの初めへ戻す。
    ///
    /// # 契約
    /// - 拒む: 調べている途中で、まだ分からないか流せなければ [`Unplayable`]
    /// - 後: 分かったことは残り、何も渡していない流れになる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(super) fn rewind(&mut self) -> Result<(), Unplayable> {
        if let Stage::Examined(_) = self.stage {
            self.stage = Stage::Known(self.facts()?.ok_or(Unplayable::Untimed)?);
        }
        self.going = Going::default();
        Ok(())
    }

    /// 頭と終わりから分かること。
    ///
    /// 映像と音の両方の頭が揃うか、全てを渡し終えるまでは分からない。
    ///
    /// # 契約
    /// - 拒む: システムヘッダにあるものが無ければ [`Unplayable::Absent`]、時刻が無ければ [`Unplayable::Untimed`]、形が測っていないものなら [`Unplayable::Shape`]
    /// - 後: 続きを読まずに答えられれば分かったこと、他は `None` @test(facts_are_ready_when_both_headers_are) @test(the_length_is_the_measured_one)
    pub(super) fn facts(&self) -> Result<Option<Facts>, Unplayable> {
        let heads = match &self.stage {
            Stage::Known(facts) => return Ok(Some(facts.clone())),
            Stage::Examined(heads) => heads,
        };
        let (pictures, sounds) = (self.pictures()?, self.sounds());
        if !self.going.ended && (pictures.is_none() || sounds.is_none()) {
            return Ok(None);
        }
        let declared = self.going.splitter.declared();
        if (declared.video && pictures.is_none()) || (declared.audio && sounds.is_none()) || (pictures.is_none() && sounds.is_none()) {
            return Err(Unplayable::Absent);
        }
        let (picture, sound) = (heads.picture, heads.sound);
        if (pictures.is_some() && picture.is_none()) || (sounds.is_some() && sound.is_none()) {
            return Err(Unplayable::Untimed);
        }
        let origin = picture.into_iter().chain(sound).min().ok_or(Unplayable::Untimed)?;
        let length = match heads.tail.clone() {
            None => Moment(0),
            Some(mut tail) => {
                // 途中で終わる最後の組も、ある分だけ数える。
                tail.finish()?;
                let rate = self.going.video.opened().map(|video| video.sequence().rate);
                let picture = rate.and_then(|rate| last_shown(&tail.take_video(), rate));
                let last = picture.max(sound_end(&tail.take_audio())).ok_or(Unplayable::Untimed)?;
                Moment::between(origin, last).ok_or(Unplayable::Untimed)?
            }
        };
        let speed = self.going.splitter.speed().ok_or(Unplayable::Broken)?;
        Ok(Some(Facts { pictures, sounds, tail: speed.saturating_mul(TAIL_BYTES), length, origin }))
    }
}

/// 並びの数。
///
/// # 契約
/// - 後: 1 か 2 @test(facts_are_ready_when_both_headers_are)
///
/// 篩型で絞らない: 二つの値の表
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
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
fn enough(pictures: Option<usize>, sounds: Option<usize>) -> bool {
    (pictures.is_some() || sounds.is_some()) && pictures.is_none_or(|unread| unread > PICTURES_AHEAD) && sounds.is_none_or(|unread| unread > SOUNDS_AHEAD)
}

/// 一枚 `bytes` バイトの絵を `period` ごとに流す、一秒のビット数。
///
/// # 契約
/// - 拒む: 一枚の時間が正でないか、答えが 32 ビットに収まらなければ `None`
/// - 後: 四捨五入したビット数 @kani(quartz_movie_bit_rate) @test(bit_rates_are_the_measured_ones)
///
/// 篩型で絞らない: 大きさはどの値でも (範囲は答えで分ける)
pub(super) fn bit_rate(bytes: u32, period: Moment) -> Option<u32> {
    let period = u64::try_from(period.0).ok().filter(|period| *period != 0)?;
    let bits = u64::from(bytes).checked_mul(80_000_000)?;
    u32::try_from(bits.checked_add(period / 2)?.checked_div(period)?).ok()
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
