//! MPEG-1 の動画の再生の計算: 動画の時刻に沿って、見せる絵と鳴らす音を決める。
//!
//! 動画の時刻は 0 から始まる。映像と音の始まりは、多重化されたストリームに書かれた見せる時刻の、早い方からの差。絵は見せる
//! 速さの間隔で替わり、音は標本の速さで進む。最後の絵を一つ分の間見せ、音を鳴らし終えたら終わる。ゲストのメモリや窓には触れない。

use sake_num::{Absent, Clamped, OrAbsent};
use sake_save::Save;
use std::rc::Rc;

use kome::{Duration, Instant};
use sake_mpeg1::{Broken, Elementary, Frame, Size, Streams};

use crate::wave::pcm::Pcm;

use self::query::TimeFormat;

/// 一秒のナノ秒。
const NANOS: u64 = 1_000_000_000;
/// 一ミリ秒のナノ秒。
const MILLI: u64 = 1_000_000;
/// 見せる時刻の一秒の数 (90 kHz)。
const TICKS: u32 = 90_000;
/// 一つの標本のビット。
const SAMPLE_BITS: u16 = 16;

/// `count` 個を 1 秒に `rate` 個ずつ数えるナノ秒 (切り上げ)。
///
/// # 契約
/// - 後: `count` / `rate` 秒以上の最も短いナノ秒 (u64 の上限で止まる)。`rate` が 0 なら 0 @test(spans_round_up)
fn span(count: u64, rate: u32) -> u64 {
    let Some(rate) = std::num::NonZeroU64::new(u64::from(rate)) else { return 0 };
    // 余りは rate (32 ビット) より小さいので、ナノ秒を掛けても 64 ビットに収まる。
    let rest = (count % rate).saturating_mul(NANOS).div_ceil(rate.get());
    (count / rate).saturating_mul(NANOS).saturating_add(rest)
}

/// 映像の要素ストリームの絵の始まり (開始の符号 00 00 01 00) の数。
fn picture_count(data: &[u8]) -> u32 {
    let count = data.windows(4).filter(|code| *code == [0, 0, 1, 0]).count();
    u32::clamped(count)
}

/// 次に進める時刻が時計を越えた。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockEnd;

/// 進めた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// 今見えている絵が替わったなら、その絵。
    pub picture: Option<Rc<Frame>>,
    /// 前から今までに鳴った音のバイト。
    pub sound: Vec<u8>,
    /// 次に進める動画の時刻。終わったなら `None`。
    pub next: Option<Duration>,
}

impl Step {
    /// 時刻 `now` に動画の時刻 `at` まで進めた後、次に進める時刻。
    ///
    /// # 契約
    /// - 拒む: 次に進める時刻が時計を越えれば `ClockEnd`
    /// - 後: `now` に待つ時間を足した時刻。次の時刻の無い動画は `None` @test(a_step_waits_until_the_next_one)
    ///
    /// # Errors
    /// 時計を越える時刻。
    pub fn wake(&self, at: Duration, now: Instant) -> Result<Option<Instant>, ClockEnd> {
        self.wait(at).map(|wait| now.checked_add(wait).ok_or(ClockEnd)).transpose()
    }

    /// 時刻 `at` まで進めた後、次に進めるまで待つ時間。
    ///
    /// # 契約
    /// - 拒む: 次の時刻の無い (終わった) 動画は `None`
    /// - 後: 次の時刻から `at` を引いた時間 (過ぎていれば 0) @test(a_step_waits_until_the_next_one)
    #[must_use]
    pub fn wait(&self, at: Duration) -> Option<Duration> {
        self.next.map(|next| Duration::from_nanos(next.nanos().saturating_sub(at.nanos())))
    }
}

/// 開いた動画。
#[derive(Clone, Debug, Save)]
pub struct Movie {
    size: Size,
    /// 映像の絵の数。
    frames: u32,
    /// 最後の絵が出る時刻と音の終わりの、遅い方 (ミリ秒の単位の長さの元)。
    last: u64,
    pictures: Pictures,
    sounds: Option<Sounds>,
}

impl Movie {
    /// 動画のファイルの中身から。
    ///
    /// # 契約
    /// - 拒む: 多重化されたストリームでないか、映像が無いか、復号できなければ [`Broken`]
    /// - 後: 動画の時刻 0 の前で待つ動画 @test(a_movie_shows_every_picture_and_plays_every_sample)
    pub fn open(file: &[u8]) -> Result<Movie, Broken> {
        let streams = Streams::of(file)?;
        let video = streams.video.ok_or(Broken::Header)?;
        let ticks = |stream: &Elementary| stream.start.map(sake_mpeg1::Ticks::count);
        let starts = (ticks(&video), streams.audio.as_ref().and_then(ticks));
        let first = starts.0.into_iter().chain(starts.1).min().absent(Absent::Empty, 0);
        let start = |ticks: Option<u64>| span(ticks.absent(Absent::NotFound, first).saturating_sub(first), TICKS);
        let frames = picture_count(&video.data);
        let pictures = Pictures::open(video, start(starts.0))?;
        let heard = streams.audio.as_ref().and_then(|audio| audio.sounded);
        let heard = heard.map(sake_mpeg1::Ticks::count).map(|ticks| span(ticks.saturating_sub(first), TICKS)).absent(Absent::NotFound, 0);
        let sounds = streams.audio.map(|audio| Sounds::open(audio, start(starts.1))).transpose()?;
        let last = pictures.start.saturating_add(pictures.span(frames.saturating_sub(1))).max(heard);
        Ok(Movie { size: pictures.video.sequence().size, frames, last, pictures, sounds })
    }

    /// 映像の絵の数 (MCI のコマの単位の長さ)。
    ///
    /// # 契約
    /// - 後: ストリームの絵の始まりの数 @test(a_movie_shows_every_picture_and_plays_every_sample) @test(positions_count_the_pictures)
    #[must_use]
    pub const fn frames(&self) -> u32 {
        self.frames
    }

    /// ミリ秒の単位の長さ: 最後の絵が出る時刻と音の終わりの遅い方までのミリ秒の、次の整数 (guest/mciset.golden)。
    ///
    /// # 契約
    /// - 後: 遅い方の時刻を超える最も小さいミリ秒 (u32 の上限で止まる) @test(positions_count_the_pictures)
    #[must_use]
    pub fn milliseconds(&self) -> u32 {
        u32::clamped((self.last / MILLI).saturating_add(1))
    }

    /// 動画の時刻 `at` のミリ秒の位置。
    ///
    /// # 契約
    /// - 後: 長さを越えない @test(positions_count_the_pictures) @test(frame_numbers_grow_up_to_the_length)
    #[must_use]
    pub fn millisecond_at(&self, at: Duration) -> u32 {
        u32::clamped(at.nanos() / MILLI).min(self.milliseconds())
    }

    /// 単位 `format` で始めた再生が、終わりまで進んで止まる位置 (guest/mciset.golden)。
    ///
    /// # 契約
    /// - 後: ミリ秒なら長さ、コマならすべての絵の間の後 @test(positions_count_the_pictures)
    #[must_use]
    pub fn stop_at(&self, format: TimeFormat) -> Duration {
        Duration::from_nanos(match format {
            TimeFormat::Milliseconds => u64::from(self.milliseconds()).saturating_mul(MILLI),
            TimeFormat::Frames => self.pictures.start.saturating_add(self.pictures.span(self.frames)),
        })
    }

    /// 動画の時刻 `at` のコマの番号 (MCI の位置)。
    ///
    /// # 契約
    /// - 後: 最初の絵の時刻からの時間に入る絵の間の数で、絵の数を越えない @test(positions_count_the_pictures)
    #[must_use]
    pub fn frame_at(&self, at: Duration) -> u32 {
        let rate = self.pictures.rate;
        let periods = u64::from(rate.frames).saturating_mul(at.nanos().saturating_sub(self.pictures.start));
        let per = u64::from(rate.seconds).saturating_mul(NANOS);
        let frame = periods.checked_div(per).absent(Absent::Empty, 0);
        match u32::try_from(frame) {
            Ok(frame) => frame.min(self.frames),
            Err(_) => self.frames,
        }
    }

    /// 絵の大きさ。
    ///
    /// # 契約
    /// - 後: ストリームに書かれた大きさ @test(a_movie_shows_every_picture_and_plays_every_sample)
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// 音の形式。音が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 音が無ければ `None`
    /// - 後: 16 ビットの PCM @test(a_movie_shows_every_picture_and_plays_every_sample)
    #[must_use]
    pub fn sound(&self) -> Option<Pcm> {
        self.sounds.as_ref().map(|sounds| sounds.pcm)
    }

    /// 動画の時刻 `at` まで進める。
    ///
    /// # 契約
    /// - 拒む: 復号できない所に来れば [`Broken`]
    /// - 後: `at` に見える絵と、前から `at` までの音と、次に進める時刻 (次の絵か、終わり) @test(a_movie_shows_every_picture_and_plays_every_sample) @test(late_steps_show_only_the_last_picture)
    /// - 失敗: 変えうる self — 壊れた所の手前まで進む
    pub fn step(&mut self, at: Duration) -> Result<Step, Broken> {
        let picture = self.pictures.step(at.nanos())?;
        let sound = match self.sounds.as_mut() {
            Some(sounds) => sounds.step(at.nanos())?,
            None => Vec::new(),
        };
        let next = if self.pictures.next.is_some() {
            self.pictures.due()
        } else {
            match self.sounds.as_mut() {
                Some(sounds) => self.pictures.due().max(sounds.end()?),
                None => self.pictures.due(),
            }
        };
        Ok(Step { picture, sound, next: (next > at.nanos()).then(|| Duration::from_nanos(next)) })
    }
}

#[cfg(test)]
mod tests;
pub mod device;
pub mod motion;
pub mod run;
pub mod query;
mod streams;
use self::streams::{Pictures, Sounds};
