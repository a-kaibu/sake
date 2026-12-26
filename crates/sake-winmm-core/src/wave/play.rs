//! WAVE の再生の状態と、仮想の時計に沿った進み方。
//!
//! Windows 実機との照合は guest/mciwave.c の縦断試験。

use std::num::TryFromIntError;

use kome::{Duration, Instant};
use sake_num::{Absent, OrAbsent, host_len};
use sake_save::Save;

use super::clip::Clip;
use super::pcm::Pcm;
use crate::code::Code;
use crate::unit::Unit;
use crate::words::{Goal, Reach};

/// 音を一度にホストへ渡す量 (一秒の何分の一か)。
const PIECES: u32 = 10;

/// 再生の状態。位置は data の塊の中のバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Travel {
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

/// 鳴らす区間 (data の塊の中のバイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 始まり。
    pub from: u32,
    /// 終わり。
    pub to: u32,
}

/// 進めて鳴った音と、次に進める時刻。
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    /// 新しく鳴ったバイト。
    pub bytes: Vec<u8>,
    /// 次に進める時刻 (終わったなら `None`)。
    pub next: Option<Instant>,
}

/// 一時停止を解いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resumed {
    /// 続きから鳴り始めた。
    Started,
    /// もう鳴っていた。
    Already,
}

/// 装置の再生の進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    /// 再生の状態。
    pub travel: Travel,
    /// 今の再生の終わりの位置。
    pub end: u32,
    /// ホストへ渡した音の終わりの位置。
    pub heard: u32,
}

impl Travel {
    /// 形式 `pcm` の音を `end` まで鳴らすときの、時刻 `now` の位置。
    ///
    /// # 契約
    /// - 後: 止まっていればその位置。鳴っていれば、経過の間に鳴る整数のフレームを足した位置で、`end` で止まる @kani(mci_wave_position)
    ///
    /// 篩型で絞らない: 位置はどの値でも (`end` で止まる)
    #[must_use]
    pub fn position(self, pcm: Pcm, end: u32, now: Instant) -> u32 {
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

impl Player {
    /// 時刻 `now` の位置。
    #[must_use]
    pub fn position(self, pcm: Pcm, now: Instant) -> u32 {
        self.travel.position(pcm, self.end, now)
    }

    /// 時刻 `now` まで進める。
    ///
    /// # 契約
    /// - 拒む: 鳴っていなければ `None` で何も変えない
    /// - 後: 前に渡した所から今の位置までの音と、次に進める時刻。終わりに着いたら、終わりの位置で止まり、次の時刻は無い @test(the_same_audio_is_heard_whenever_it_is_advanced)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (終わりで止まる)
    pub fn advance(&mut self, clip: &Clip, now: Instant) -> Option<Step> {
        let Travel::Playing { anchor, base } = self.travel else { return None };
        let at = self.position(clip.pcm, now);
        let range = host_len(self.heard)..host_len(at);
        let bytes = clip.data.get(range).absent(Absent::PastEnd, &[]).to_vec();
        self.heard = at;
        if at >= self.end {
            self.travel = Travel::Stopped { at };
            return Some(Step { bytes, next: None });
        }
        let piece = (clip.pcm.rate() / PIECES).max(1).saturating_mul(u32::from(clip.pcm.block()));
        let target = at.saturating_add(piece).min(self.end);
        let wait = clip.pcm.nanos_for(u64::from(target.saturating_sub(base)));
        let next = anchor.checked_add(Duration::from_nanos(wait)).absent(Absent::OutOfRange, Instant::from_nanos(u64::MAX));
        Some(Step { bytes, next: Some(next) })
    }

    /// `at` で止まる。
    pub const fn halt(&mut self, at: u32) {
        self.travel = Travel::Stopped { at };
    }

    /// 時刻 `now` から `segment` を鳴らし始める。
    pub const fn start(&mut self, segment: Segment, now: Instant) {
        self.travel = Travel::Playing { anchor: now, base: segment.from };
        self.end = segment.to;
        self.heard = segment.from;
    }

    /// 今の位置 `at` で一時停止する。呼ぶ前に [`Player::advance`] で同じ時刻まで進めておく。
    ///
    /// # 契約
    /// - 後: 鳴っていれば `at` で一時停止する。一時停止していれば何も変えない。止まっていれば MCIERR_NONAPPLICABLE_FUNCTION @test(the_same_audio_is_heard_whenever_it_is_advanced) @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    pub const fn pause(&mut self, at: u32) -> Result<(), Code> {
        match self.travel {
            Travel::Playing { .. } => {
                self.travel = Travel::Paused { at };
                Ok(())
            }
            Travel::Paused { .. } => Ok(()),
            Travel::Stopped { .. } => Err(Code::NonapplicableFunction),
        }
    }

    /// 時刻 `now` に一時停止を解く。
    ///
    /// # 契約
    /// - 後: 一時停止していれば続きから鳴る。鳴っていれば何も変えない。止まっていれば MCIERR_NONAPPLICABLE_FUNCTION @test(the_same_audio_is_heard_whenever_it_is_advanced) @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    pub const fn resume(&mut self, now: Instant) -> Result<Resumed, Code> {
        match self.travel {
            Travel::Stopped { .. } => Err(Code::NonapplicableFunction),
            Travel::Playing { .. } => Ok(Resumed::Already),
            Travel::Paused { at } => {
                self.travel = Travel::Playing { anchor: now, base: at };
                Ok(Resumed::Started)
            }
        }
    }
}

/// 装置の単位の `value` の位置。
///
/// # 契約
/// - 拒む: 長さを越える値は MCIERR_OUTOFRANGE
/// - 後: 位置のバイト (長さで止まる) @test(ranges_are_checked_in_the_unit)
///
/// 篩型で絞らない: 値はどれでも (長さと比べる)
fn place(unit: Unit, clip: &Clip, value: u32) -> Result<u32, Code> {
    let block = u32::from(clip.pcm.block());
    if value > unit.measure(clip.len, clip.rate, block) {
        return Err(Code::OutOfRange);
    }
    Ok(unit.place(value, clip.rate, block).min(clip.len))
}

/// 今の位置 `current` から始める再生の区間。
///
/// # 契約
/// - 拒む: 長さを越えるか始まりが終わりを越える範囲は MCIERR_OUTOFRANGE
/// - 後: from が無ければ今の位置から、to が無ければ終わりまで @test(ranges_are_checked_in_the_unit) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 範囲はどの値でも (長さと比べる)
pub fn range(unit: Unit, clip: &Clip, current: u32, reach: Reach) -> Result<Segment, Code> {
    let from = match reach.from {
        Some(value) => place(unit, clip, value)?,
        None => current,
    };
    let to = match reach.to {
        Some(value) => place(unit, clip, value)?,
        None => clip.len,
    };
    if from > to { Err(Code::OutOfRange) } else { Ok(Segment { from, to }) }
}

/// seek の行き先の位置。
///
/// # 契約
/// - 拒む: 長さを越える位置は MCIERR_OUTOFRANGE
/// - 後: 行き先の位置のバイト @test(ranges_are_checked_in_the_unit) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (長さと比べる)
pub fn goal(unit: Unit, clip: &Clip, goal: Goal) -> Result<u32, Code> {
    match goal {
        Goal::Start => Ok(0),
        Goal::End => Ok(clip.len),
        Goal::At(value) => place(unit, clip, value),
    }
}

#[cfg(test)]
mod tests;
