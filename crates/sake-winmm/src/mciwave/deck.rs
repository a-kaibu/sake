//! WAVE の装置の状態と、仮想の時計に沿った進み方 (ゲストのメモリにもホストにも触れない)。

use std::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use kome::{Duration, Instant, ObjectId, ThreadId};

use sake::win::args::Hwnd;
use super::super::device::Pcm;
use sake_winmm_core::code::Code;
use sake_winmm_core::words::{Goal, Reach};
use super::clip::Clip;
use sake_winmm_core::unit::Unit;

/// 音を一度にホストへ渡す量 (一秒の何分の一か)。
const PIECES: u32 = 10;

/// 再生の状態。位置は data の塊の中のバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Travel {
    /// 止まっている。
    #[save(1)]
    Stopped {
        /// 位置。
        #[save(1)]
        at: u32,
    },
    /// 一時停止している。
    #[save(2)]
    Paused {
        /// 位置。
        #[save(1)]
        at: u32,
    },
    /// 鳴っている。`anchor` の時刻に位置が `base` だった。
    #[save(3)]
    Playing {
        /// 鳴り始めた時刻。
        #[save(1)]
        anchor: Instant,
        /// そのときの位置。
        #[save(2)]
        base: u32,
    },
}

impl Travel {
    /// 形式 `pcm` の音を `end` まで鳴らすときの、時刻 `now` の位置。
    ///
    /// # 契約
    /// - 後: 止まっていればその位置。鳴っていれば、経過の間に鳴る整数のフレームを足した位置で、`end` で止まる @kani(mci_wave_position)
    ///
    /// 篩型で絞らない: 位置はどの値でも (`end` で止まる)
    pub(super) fn position(self, pcm: Pcm, end: u32, now: Instant) -> u32 {
        match self {
            Travel::Stopped { at } | Travel::Paused { at } => at,
            Travel::Playing { anchor, base } => {
                let played = pcm.bytes_in(now.nanos().saturating_sub(anchor.nanos()));
                match u32::try_from(u64::from(base).saturating_add(played)) {
                    Ok(at) => at.min(end),
                    Err(TryFromIntError { .. }) => end,
                }
            }
        }
    }
}

/// 開いた WAVE のファイル。
#[derive(Debug, Save)]
pub(super) struct Media {
    /// 完全な名前。
    #[save(1)]
    pub full: String,
    /// 中身。
    #[save(2)]
    pub clip: Clip,
}

/// 進めた装置の、鳴らすものと次の時刻。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Advance {
    /// 新しく鳴ったバイト。
    pub bytes: Vec<u8>,
    /// 次に進める時刻 (終わったなら `None`)。
    pub next: Option<Instant>,
}

/// 開いた WAVE の装置。
#[derive(Debug, Save)]
pub(super) struct Deck {
    /// 開いたスレッド。
    #[save(1)]
    pub owner: ThreadId,
    /// 別名 (無ければ開いた名前)。
    #[save(2)]
    pub name: String,
    /// 開いたファイル。
    #[save(3)]
    pub media: Option<Media>,
    /// 位置と長さの単位。
    #[save(4)]
    pub unit: Unit,
    /// 再生の状態。
    #[save(5)]
    pub travel: Travel,
    /// 今の再生の終わりの位置。
    #[save(6)]
    pub end: u32,
    /// ホストへ渡した音の終わりの位置。
    #[save(7)]
    pub heard: u32,
    /// 終わりに知らせるウィンドウ。
    #[save(8)]
    pub notify: Option<Hwnd>,
    /// 音の流れを開いている。
    #[save(9)]
    pub sounding: bool,
    /// 一度だけ鳴らすために開いた (止まったら閉じる)。
    #[save(10)]
    pub once: bool,
    /// 再生の終わりを待つスレッドを起こす資源。
    #[save(11)]
    pub ended: Option<ObjectId>,
}

impl Deck {
    /// 止まっている装置。
    ///
    /// # 契約
    /// - 後: 位置 0 で止まり、単位がミリ秒の装置 @test(a_play_runs_to_its_end)
    pub(super) const fn new(owner: ThreadId, name: String, media: Option<Media>) -> Deck {
        Deck { owner, name, media, unit: Unit::Millis, travel: Travel::Stopped { at: 0 }, end: 0, heard: 0, notify: None, sounding: false, once: false, ended: None }
    }

    /// 時刻 `now` まで進める。
    ///
    /// # 契約
    /// - 拒む: 鳴っていなければ `None` で何も変えない
    /// - 後: 前に渡した所から今の位置までの音と、次に進める時刻。終わりに着いたら、終わりの位置で止まり、次の時刻は無い @test(a_play_runs_to_its_end)
    /// - 変える: self
    pub(super) fn advance(&mut self, now: Instant) -> Option<Advance> {
        let (Travel::Playing { anchor, base }, Some(media)) = (self.travel, &self.media) else { return None };
        let clip = &media.clip;
        let at = self.travel.position(clip.pcm, self.end, now);
        let range = sake::guest::host_len(self.heard)..sake::guest::host_len(at);
        let bytes = clip.data.get(range).absent(Absent::PastEnd, &[]).to_vec();
        self.heard = at;
        if at >= self.end {
            self.travel = Travel::Stopped { at };
            return Some(Advance { bytes, next: None });
        }
        let piece = (clip.pcm.rate() / PIECES).max(1).saturating_mul(u32::from(clip.pcm.block()));
        let target = at.saturating_add(piece).min(self.end);
        let wait = clip.pcm.nanos_for(u64::from(target.saturating_sub(base)));
        let next = anchor.checked_add(Duration::from_nanos(wait)).absent(Absent::OutOfRange, Instant::from_nanos(u64::MAX));
        Some(Advance { bytes, next: Some(next) })
    }

    /// 装置の単位の `value` の位置。
    ///
    /// # 契約
    /// - 拒む: 長さを越える値は MCIERR_OUTOFRANGE
    /// - 後: 位置のバイト (長さで止まる) @test(ranges_are_checked_in_the_unit)
    ///
    /// 篩型で絞らない: 値はどれでも (長さと比べる)
    fn place(&self, clip: &Clip, value: u32) -> Result<u32, Code> {
        let block = u32::from(clip.pcm.block());
        if value > self.unit.measure(clip.len, clip.rate, block) {
            return Err(Code::OutOfRange);
        }
        Ok(self.unit.place(value, clip.rate, block).min(clip.len))
    }

    /// 時刻 `now` に始める再生の、始まりと終わりの位置。
    ///
    /// # 契約
    /// - 拒む: ファイルの無い装置は MCIERR_UNSUPPORTED_FUNCTION、長さを越えるか始まりが終わりを越える範囲は MCIERR_OUTOFRANGE
    /// - 後: from が無ければ今の位置から、to が無ければ終わりまで @test(ranges_are_checked_in_the_unit) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (長さと比べる)
    pub(super) fn range(&self, reach: Reach, now: Instant) -> Result<(u32, u32), Code> {
        let Some(Media { clip, .. }) = &self.media else { return Err(Code::UnsupportedFunction) };
        let from = match reach.from {
            Some(value) => self.place(clip, value)?,
            None => self.travel.position(clip.pcm, self.end, now),
        };
        let to = match reach.to {
            Some(value) => self.place(clip, value)?,
            None => clip.len,
        };
        if from > to { Err(Code::OutOfRange) } else { Ok((from, to)) }
    }

    /// seek の行き先の位置。
    ///
    /// # 契約
    /// - 拒む: ファイルの無い装置は MCIERR_UNSUPPORTED_FUNCTION、長さを越える位置は MCIERR_OUTOFRANGE
    /// - 後: 行き先の位置のバイト @test(ranges_are_checked_in_the_unit) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (長さと比べる)
    pub(super) fn goal(&self, goal: Goal) -> Result<u32, Code> {
        let Some(Media { clip, .. }) = &self.media else { return Err(Code::UnsupportedFunction) };
        match goal {
            Goal::Start => Ok(0),
            Goal::End => Ok(clip.len),
            Goal::At(value) => self.place(clip, value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Advance, Clip, Code, Deck, Goal, Instant, Media, Pcm, Reach, Travel, Unit};

    /// 8000 バイト毎秒の 2000 フレームの装置。
    fn deck() -> Deck {
        let pcm = Pcm::new(1, 1, 8000, 8000, 1, 8).unwrap();
        let clip = Clip { pcm, rate: 8000, data: vec![7; 2000], len: 2000 };
        let [owner] = sake_testkit::some_threads().unwrap();
        Deck::new(owner, "se".to_owned(), Some(Media { full: "C:\\se.wav".to_owned(), clip }))
    }

    /// 百ミリ秒ずつ音を渡し、終わりの時刻に終わりの位置で止まる。
    #[test]
    fn a_play_runs_to_its_end() {
        let mut deck = deck();
        let start = Instant::from_nanos(5);
        assert_eq!(deck.advance(start), None);
        deck.travel = Travel::Playing { anchor: start, base: 0 };
        deck.end = 2000;
        let mut now = start;
        let mut lengths = Vec::new();
        while let Some(Advance { bytes, next }) = deck.advance(now) {
            lengths.push(bytes.len());
            now = match next {
                Some(next) => next,
                None => now,
            };
        }
        assert_eq!((lengths, now, deck.travel), (vec![0, 800, 800, 400], Instant::from_nanos(250_000_005), Travel::Stopped { at: 2000 }));
    }

    /// 範囲は今の単位で長さと比べ、始まりは終わりを越えない。
    #[test]
    fn ranges_are_checked_in_the_unit() {
        let mut deck = deck();
        let now = Instant::from_nanos(0);
        let range = |deck: &Deck, from, to| deck.range(Reach { from, to }, now);
        assert_eq!(range(&deck, Some(50), Some(100)), Ok((400, 800)));
        assert_eq!(range(&deck, None, None), Ok((0, 2000)));
        assert_eq!(range(&deck, Some(100), Some(50)), Err(Code::OutOfRange));
        assert_eq!(range(&deck, Some(0), Some(251)), Err(Code::OutOfRange));
        assert_eq!((deck.goal(Goal::End), deck.goal(Goal::At(250)), deck.goal(Goal::At(1000))), (Ok(2000), Ok(2000), Err(Code::OutOfRange)));
        deck.unit = Unit::Samples;
        assert_eq!(deck.goal(Goal::At(1000)), Ok(1000));
        deck.media = None;
        assert_eq!((deck.goal(Goal::Start), range(&deck, None, None)), (Err(Code::UnsupportedFunction), Err(Code::UnsupportedFunction)));
    }
}
