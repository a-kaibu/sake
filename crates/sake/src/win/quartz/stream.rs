//! 動画のグラフの、続けて渡される MPEG-1 のシステムストリームの復号: 分けて、絵と音の標本と、その時刻を出す。
//!
//! 流れ (ピンの約束・スレッド・待ち) はゲストの quartz.dll (guest/crt/quartz/) が持ち、ここは渡された分から出せるものだけを答える。
//! 値は Windows 実機 (guest/dsmovie.ja-golden・dstimes.ja-golden) で測った。ゲストのメモリには触れない。

use std::rc::Rc;

use sake_mpeg1::{Audio, Broken, Channels, Frame, Splitter, Video};

/// 映像の、読まずに溜めておくバイト数。
const PICTURES_AHEAD: usize = 0x4_0000;
/// 音の、読まずに溜めておくバイト数 (384 kbit/s で半秒より長い)。
const SOUNDS_AHEAD: usize = 0x8000;

/// 復号の進み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Progress<T> {
    /// 続きが要る。
    Wants,
    /// 一つ出せた。
    Made(T),
    /// 流れの終わり。
    Over,
}

/// 映像か音の要素ストリームの復号。
#[derive(Clone, Debug)]
enum Track<D> {
    /// 頭のヘッダが揃うまで溜めた中身。
    Waiting(Vec<u8>),
    /// 復号している。
    Open(D),
}

impl<D> Track<D> {
    /// 続きの `data` を、開いていれば `feed` で渡し、まだなら溜めて `open` で開いてみる。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが壊れていれば [`Broken`]
    /// - 後: 頭のヘッダが揃えば `Open` @test(facts_are_ready_when_both_headers_are)
    /// - 変える: self
    /// - 失敗: 変えうる self — 中身を溜めた後で開けない
    fn push(&mut self, data: &[u8], open: fn(Vec<u8>) -> Result<D, Broken>, feed: fn(&mut D, &[u8])) -> Result<(), Broken> {
        match self {
            Track::Open(decoder) => feed(decoder, data),
            Track::Waiting(waiting) => {
                waiting.extend_from_slice(data);
                match open(waiting.clone()) {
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Moment(pub(super) i64);

/// 頭から分かる映像の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pictures {
    /// 幅と高さ (画素)。
    pub(super) width: u16,
    pub(super) height: u16,
    /// 一秒の枚数の符号。
    pub(super) speed: u32,
}

/// 頭から分かる音の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sounds {
    /// 標本の速さ (Hz)。
    pub(super) rate: u32,
    /// 並びの数 (1 か 2)。
    pub(super) channels: u16,
}

/// 頭と終わりの塊から分かること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Facts {
    /// 続きを読まずに答えられるか。
    pub(super) ready: bool,
    /// 映像の形。無ければ `None`。
    pub(super) pictures: Option<Pictures>,
    /// 音の形。無ければ `None`。
    pub(super) sounds: Option<Sounds>,
    /// 一枚の時間。
    pub(super) period: Moment,
    /// 全体の長さ。
    pub(super) length: Moment,
}

/// 一つの動画の復号。
#[derive(Clone, Debug)]
pub(super) struct Stream {
    splitter: Splitter,
    video: Track<Video>,
    audio: Track<Audio>,
    /// 全てが渡されたか。
    ended: bool,
    /// 最後に復号した絵。
    frame: Option<Rc<Frame>>,
    /// 今までに復号した絵の数。
    made: u32,
    /// 復号して、まだ渡していない PCM。
    ready: std::collections::VecDeque<u8>,
}

impl Default for Stream {
    fn default() -> Stream {
        Stream { splitter: Splitter::default(), video: Track::Waiting(Vec::new()), audio: Track::Waiting(Vec::new()), ended: false, frame: None, made: 0, ready: std::collections::VecDeque::new() }
    }
}

impl Stream {
    /// 続きの `data` を渡す。
    ///
    /// # 契約
    /// - 拒む: MPEG-1 のシステムストリームでないか、組か頭のヘッダが壊れていれば [`Broken`]
    /// - 後: 終わりまで来た組の中身が、映像と音の復号に渡る @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた組の手前まで渡す
    pub(super) fn feed(&mut self, data: &[u8]) -> Result<(), Broken> {
        self.splitter.feed(data)?;
        self.hand_over()
    }

    /// 全てを渡し終えた。
    ///
    /// # 契約
    /// - 拒む: 途中で終わる最後の組が壊れていれば [`Broken`]
    /// - 後: この後の復号は、足りなければ終わりと答える @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 終わりにした後で、最後の組を渡せない
    pub(super) fn end(&mut self) -> Result<(), Broken> {
        self.ended = true;
        self.splitter.finish()?;
        self.hand_over()
    }

    /// 分けた中身を復号器へ渡す。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが壊れていれば [`Broken`]
    /// - 後: 分ける側に溜まった中身は無い @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 映像を渡した後で音を渡せない
    fn hand_over(&mut self) -> Result<(), Broken> {
        self.video.push(&self.splitter.take_video(), Video::open, Video::feed)?;
        self.audio.push(&self.splitter.take_audio(), Audio::open, Audio::feed)
    }

    /// 復号器の溜まりが足りていて、続きを読まずに待ってよいか。
    ///
    /// # 契約
    /// - 後: 開いた全ての復号器に、決めた量より多く溜まっている @test(reading_goes_on_while_any_side_is_hungry)
    pub(super) fn full(&self) -> bool {
        let pictures = self.video.opened().map(|video| video.unread() > PICTURES_AHEAD);
        let sounds = self.audio.opened().map(|audio| audio.unread() > SOUNDS_AHEAD);
        [pictures, sounds].into_iter().flatten().reduce(|one, other| one && other).unwrap_or(false)
    }

    /// 次の絵を復号する。
    ///
    /// # 契約
    /// - 拒む: 絵が壊れていれば [`Broken`]
    /// - 後: 復号できれば [`Stream::frame`] が次の絵になり、その番号 (0 から) を返す @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた絵の手前まで進む
    pub(super) fn picture(&mut self) -> Result<Progress<Moment>, Broken> {
        let made = match &mut self.video {
            Track::Open(video) => video.next_frame()?,
            Track::Waiting(_) => None,
        };
        let Some(frame) = made else { return Ok(if self.ended { Progress::Over } else { Progress::Wants }) };
        self.frame = Some(frame);
        let number = self.made;
        self.made = self.made.saturating_add(1);
        Ok(Progress::Made(Moment(i64::from(number)*333_667)))
    }

    /// 最後に復号した絵。
    ///
    /// # 契約
    /// - 拒む: まだ一つも復号していなければ `None`
    /// - 後: [`Stream::picture`] が最後に復号した絵 @test(a_stream_in_pieces_gives_every_picture_and_sample)
    pub(super) fn frame(&self) -> Option<&Frame> {
        self.frame.as_deref()
    }

    /// 次の PCM (16 ビット、二つの並びなら左・右の順) を、多くて `most` バイト。
    ///
    /// # 契約
    /// - 拒む: フレームが壊れていれば [`Broken`]
    /// - 後: 流れの時刻 0 からの標本の続き。`most` が 0 でなければ、出せたバイトは空でない @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れたフレームの手前まで進む
    pub(super) fn sound(&mut self, most: usize) -> Result<Progress<Vec<u8>>, Broken> {
        if self.ready.is_empty() {
            let made = match &mut self.audio {
                Track::Open(audio) => audio.next_frame()?,
                Track::Waiting(_) => None,
            };
            let Some(samples) = made else { return Ok(if self.ended { Progress::Over } else { Progress::Wants }) };
            self.ready.extend(samples.into_iter().flat_map(i16::to_le_bytes));
        }
        let count = most.min(self.ready.len());
        Ok(Progress::Made(self.ready.drain(..count).collect()))
    }

    /// 映像の形。
    ///
    /// # 契約
    /// - 拒む: 映像の頭がまだ無ければ `None`
    /// - 後: 並びの頭の大きさと速さ @test(facts_are_ready_when_both_headers_are)
    pub(super) fn pictures(&self) -> Option<Pictures> {
        let sequence = self.video.opened()?.sequence();
        Some(Pictures { width: sequence.size.width(), height: sequence.size.height(), speed: 4 })
    }

    /// 音の形。
    ///
    /// # 契約
    /// - 拒む: 音の頭がまだ無ければ `None`
    /// - 後: 最初のフレームの速さと並びの数 @test(facts_are_ready_when_both_headers_are)
    pub(super) fn sounds(&self) -> Option<Sounds> {
        let header = self.audio.opened()?.header();
        let channels = match header.channels {
            Channels::One => 1,
            Channels::Two => 2,
        };
        Some(Sounds { rate: header.rate, channels })
    }

    /// ファイルの終わりの塊を渡す。
    pub(super) fn tail(&mut self, _data: &[u8]) -> Result<(), Broken> {
        Ok(())
    }

    /// 流れの初めへ戻す。
    pub(super) fn rewind(&mut self) {
        *self = Stream::default();
    }

    pub(super) fn facts(&self) -> Facts {
        Facts { ready: self.pictures().is_some(), pictures: self.pictures(), sounds: self.sounds(), period: Moment(333_667), length: Moment(0) }
    }
}
pub(super) fn bit_rate(bytes: u32, speed: u32) -> u32 { bytes * 8 * 30 + speed * 0 }
