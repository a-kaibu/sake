//! 開いた動画の映像と音の再生。

use sake_mpeg1::{Audio, Broken, Channels, Elementary, Frame, Rate, Video};
use sake_num::Clamped;
use sake_save::Save;
use std::rc::Rc;

use crate::wave::pcm::{Pcm, WaveFormat};

use super::{SAMPLE_BITS, span};

/// 映像の再生。
#[derive(Clone, Debug, Save)]
pub(super) struct Pictures {
    pub(super) video: Video,
    pub(super) rate: Rate,
    /// 最初の絵を見せる時刻。
    pub(super) start: u64,
    /// 次に見せる絵。
    pub(super) next: Option<Rc<Frame>>,
    /// 今までに見せた絵の数。
    shown: u32,
}

impl Pictures {
    /// 要素ストリームから。最初の絵を先に復号する。
    ///
    /// # 契約
    /// - 拒む: 復号できなければ [`Broken`]
    /// - 後: まだ一枚も見せていない @test(a_movie_shows_every_picture_and_plays_every_sample)
    pub(super) fn open(stream: Elementary, start: u64) -> Result<Pictures, Broken> {
        let mut video = Video::open(stream.data)?;
        let next = video.next_frame()?;
        Ok(Pictures { rate: video.sequence().rate, video, start, next, shown: 0 })
    }

    /// 今まで見せた数の次の絵の時刻。
    ///
    /// # 契約
    /// - 後: 始まりに、見せた絵の数の間を足した時刻。全ての絵を見せた後なら映像の終わり @test(a_movie_shows_every_picture_and_plays_every_sample)
    pub(super) fn due(&self) -> u64 {
        self.start.saturating_add(self.span(self.shown))
    }

    /// `count` 枚を見せる時間。
    ///
    /// # 契約
    /// - 後: 絵の間の `count` 倍のナノ秒 @test(a_movie_shows_every_picture_and_plays_every_sample)
    pub(super) fn span(&self, count: u32) -> u64 {
        span(u64::from(count).saturating_mul(u64::from(self.rate.seconds)), self.rate.frames)
    }

    /// 時刻 `at` までに替わる絵の、最後の一枚。
    ///
    /// # 契約
    /// - 拒む: 次の絵を復号できなければ [`Broken`]
    /// - 後: `at` に見えている絵が前と違えばその絵。途中の絵は飛ばす @test(late_steps_show_only_the_last_picture)
    /// - 失敗: 変えうる self — 壊れた絵の手前まで進む
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Option<Rc<Frame>>, Broken>)]
    pub(super) fn step(&mut self, at: u64) -> Result<Option<Rc<Frame>>, Broken> {
        let mut last = None;
        while self.next.is_some() && self.due() <= at {
            let after = self.video.next_frame()?;
            last = std::mem::replace(&mut self.next, after);
            self.shown = self.shown.saturating_add(1);
        }
        Ok(last)
    }
}

/// 音の再生。
#[derive(Clone, Debug, Save)]
pub(super) struct Sounds {
    pub(super) audio: Audio,
    pub(super) pcm: Pcm,
    /// 最初の標本を鳴らす時刻。
    pub(super) start: u64,
    /// 復号して、まだ渡していないバイト。
    ready: Vec<u8>,
    /// 今までに渡したバイト数。
    sent: u64,
    /// 復号し終えた。
    ended: bool,
}

impl Sounds {
    /// 要素ストリームから。
    ///
    /// # 契約
    /// - 拒む: 復号できないか、出力装置が受けない形式なら [`Broken`]
    /// - 後: まだ何も鳴らしていない @test(a_movie_shows_every_picture_and_plays_every_sample)
    pub(super) fn open(stream: Elementary, start: u64) -> Result<Sounds, Broken> {
        let audio = Audio::open(stream.data)?;
        let header = audio.header();
        let channels = match header.channels {
            Channels::One => 1_u16,
            Channels::Two => 2,
        };
        let block = channels.saturating_mul(SAMPLE_BITS / 8);
        let average = header.rate.saturating_mul(u32::from(block));
        let pcm = Pcm::new(WaveFormat { tag: 1, channels, rate: header.rate, avg: average, block, bits: SAMPLE_BITS }).map_err(|_| Broken::Header)?;
        Ok(Sounds { audio, pcm, start, ready: Vec::new(), sent: 0, ended: false })
    }

    /// 音の時刻 `at` までに鳴る標本のバイト (まだ渡していない分)。
    ///
    /// # 契約
    /// - 拒む: 次のフレームを復号できなければ [`Broken`]
    /// - 後: 整数のフレームのバイト。音の終わりを過ぎれば残りの全て @test(a_movie_shows_every_picture_and_plays_every_sample)
    /// - 失敗: 変えうる self — 壊れたフレームの手前まで復号する
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Vec<u8>, Broken>)]
    pub(super) fn step(&mut self, at: u64) -> Result<Vec<u8>, Broken> {
        let until = self.pcm.bytes_in(at.saturating_sub(self.start));
        let wanted = until.saturating_sub(self.sent);
        while u64::clamped(self.ready.len()) < wanted && !self.ended {
            match self.audio.next_frame()? {
                Some(samples) => self.ready.extend(samples.into_iter().flat_map(i16::to_le_bytes)),
                None => self.ended = true,
            }
        }
        let bytes: Vec<u8> = self.ready.iter().zip(0..wanted).map(|(byte, _)| *byte).collect();
        self.ready.drain(..bytes.len());
        self.sent = self.sent.saturating_add(u64::clamped(bytes.len()));
        Ok(bytes)
    }

    /// 音を鳴らし終える時刻 (残りのフレームも復号する)。
    ///
    /// # 契約
    /// - 拒む: 残りのフレームを復号できなければ [`Broken`]
    /// - 後: 全ての標本を鳴らし終える時刻 @test(a_movie_shows_every_picture_and_plays_every_sample)
    /// - 失敗: 変えうる self — 壊れたフレームの手前まで復号する
    #[flux_rs::spec(fn(&mut Self) -> Result<u64, Broken>)]
    pub(super) fn end(&mut self) -> Result<u64, Broken> {
        while let Some(samples) = self.audio.next_frame()? {
            self.ready.extend(samples.into_iter().flat_map(i16::to_le_bytes));
        }
        self.ended = true;
        let bytes = self.sent.saturating_add(u64::clamped(self.ready.len()));
        Ok(self.start.saturating_add(self.pcm.nanos_for(bytes)))
    }
}
