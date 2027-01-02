//! 待っている時間切れと、その終わり方。時刻はナノ秒。

use super::completion::{Completion, MORE};
use crate::errno::Errno;

/// ゲストの時刻の上限 (`KTIME_MAX`)。
const LAST_TIME: u64 = i64::MAX.cast_unsigned();
/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// 時刻を測る時計。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timebase {
    /// 起きてからの時刻。
    Monotonic,
    /// 起きてからの、止まっている間も進む時刻。読みは `Monotonic` と同じで、時刻の名前空間のずれが違う。
    Boot,
    /// 壁時計。
    Real,
}

/// 二つの時計の今の時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instants {
    /// 起きてからの時刻。
    pub monotonic: u64,
    /// 壁時計。
    pub real: u64,
}

impl Instants {
    /// 時計 `clock` の読み。
    pub(super) const fn of(self, clock: Timebase) -> u64 {
        match clock {
            Timebase::Monotonic | Timebase::Boot => self.monotonic,
            Timebase::Real => self.real,
        }
    }
}

/// `struct __kernel_timespec`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timespec {
    /// 秒。
    pub seconds: i64,
    /// ナノ秒。
    pub nanos: i64,
}

/// `struct __kernel_timespec` の秒とナノ秒を、ナノ秒の長さにする。
///
/// # 契約
/// - 拒む: どちらかが負なら `None`
/// - 後: 上限を超えれば上限 @test(sake-linux-core uring::tests::timing::a_time_is_read_from_seconds_and_nanoseconds)
#[must_use]
pub fn nanoseconds(time: Timespec) -> Option<u64> {
    let Timespec { seconds, nanos } = time;
    let seconds = u64::try_from(seconds).ok()?;
    let nanos = u64::try_from(nanos).ok()?;
    Some(seconds.saturating_mul(SECOND).saturating_add(nanos).min(LAST_TIME))
}

/// 要求の時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    /// 今からの長さ。
    After(u64),
    /// 時計の指す時刻。
    At(u64),
}

impl Schedule {
    /// 時計の時刻かと、終わる時刻。
    ///
    /// # 契約
    /// - 後: 長さは起きてからの時刻に足し、上限を超えない @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    #[must_use]
    pub const fn deadline(self, now: Instants) -> (bool, u64) {
        match self {
            Schedule::After(length) => (false, now.monotonic.saturating_add(length)),
            Schedule::At(time) => (true, time),
        }
    }
}

/// 繰り返す時間切れの、次の時刻の決め方と残りの回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    /// 前の時刻が来た後の、次の時刻。
    pub schedule: Schedule,
    /// 今の分を含めた残りの回数。`None` なら限りなし。
    pub left: Option<u32>,
}

/// 待っている時間切れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// 答えに付ける値。
    pub user_data: u64,
    /// 要求の指した時計。
    pub clock: Timebase,
    /// `deadline` が時計の指す時刻か、起きてからの時刻で数える長さの終わりか。
    pub absolute: bool,
    /// この時刻になれば終わる。
    pub deadline: u64,
    /// あとこの数の答えが置かれれば終わる。`None` なら時刻だけ。
    pub remaining: Option<u32>,
    /// 繰り返すなら、その仕方。
    pub repeat: Option<Repeat>,
    /// 時刻が来たことを成功にする。
    pub expiry_succeeds: bool,
    /// 成功の答えを置かない。
    pub quiet: bool,
    /// 終われば先へ進む鎖の番号。
    pub chain: Option<u64>,
}

impl Timer {
    /// `deadline` を比べる時刻。長さで待つものは、壁時計が変わっても変わらない。
    const fn current(self, now: Instants) -> u64 {
        now.of(if self.absolute { self.clock } else { Timebase::Monotonic })
    }

    const fn answer(self, result: i32) -> Completion {
        Completion { user_data: self.user_data, result, flags: 0, chain: self.chain, hidden: false }
    }
}

const fn failed(errno: Errno) -> i32 {
    errno.number().cast_signed().wrapping_neg()
}

/// 一つの輪の、待っている時間切れ。出した順に持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    pending: Vec<Timer>,
    ended: u32,
}

impl Timers {
    /// 時間切れを足す。
    ///
    /// # 契約
    /// - 後: 待っている @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    pub fn arm(&mut self, timer: Timer) {
        self.pending.push(timer);
    }

    /// 時刻か数で終わった時間切れの数 (折り返す)。`enter` の待ちは、これが変われば戻る。
    #[must_use]
    pub const fn ended(&self) -> u32 {
        self.ended
    }

    /// 待っているものが無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// 時間切れの終わりでない答えが `posted` 個置かれた。数が満ちた時間切れの答え (置くもの) を、残りの数の少ない順に返す。
    ///
    /// # 契約
    /// - 後: 数の満ちたものは待たない。返る答えは成功で、`quiet` のものは無い @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    pub fn counted(&mut self, posted: u32) -> Vec<Completion> {
        if posted == 0 {
            return Vec::new();
        }
        let mut full = Vec::new();
        self.pending.retain_mut(|timer| match timer.remaining {
            Some(left) if left <= posted => {
                full.push((left, *timer));
                false
            }
            Some(left) => {
                timer.remaining = Some(left.saturating_sub(posted));
                true
            }
            None => true,
        });
        full.sort_by_key(|&(left, _)| left);
        self.close(full.into_iter().map(|(_, timer)| (timer, 0)))
    }

    /// 時刻の来た時間切れの答え (置くもの) を、時刻の早い順に返す。`room` は完了の輪の空き。
    ///
    /// # 契約
    /// - 後: 時刻の来たものは待たない。答えは ETIME (成功にした `quiet` のものは置かない)。繰り返すものは、過ぎた回数の分
    ///   だけ、空きのある間は続きのある旗の答えを置き、回数か空きが尽きれば終わる
    ///   @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    ///   @test(sake-linux-core uring::tests::timing::repeating_timers_end_by_count_or_room)
    pub fn expire(&mut self, now: Instants, room: u32) -> Vec<Completion> {
        self.expire_overdue(now, room, 0)
    }

    /// [`Timers::expire`] を、過ぎてから `floor` 以上のものだけに行う。連結の時間切れと、過ぎた順に混ぜて終えるため。
    ///
    /// # 契約
    /// - 後: 過ぎてから `floor` 未満のものは待ったまま @test(sake-linux-core uring::tests::timing::timers_overdue_less_than_the_floor_keep_waiting)
    pub fn expire_overdue(&mut self, now: Instants, room: u32, floor: u64) -> Vec<Completion> {
        let expired = failed(Errno::Expired);
        let (mut answers, mut room) = (Vec::new(), room);
        // (二つの時計の時刻は比べられないので、過ぎてからの長さの長い順。同じなら出した順)
        while let Some(at) = self.latest(now, floor) {
            let mut timer = self.pending.remove(at);
            match timer.repeat {
                Some(Repeat { schedule, left }) if left != Some(1) && room > 0 => {
                    room = room.saturating_sub(1);
                    self.ended = self.ended.wrapping_add(1);
                    answers.push(Completion { user_data: timer.user_data, result: expired, flags: MORE, chain: None, hidden: false });
                    // (次の長さは、来るはずだった時刻から数える。処理が遅れた分の回も置く)
                    (timer.absolute, timer.deadline) = schedule.deadline(Instants { monotonic: timer.deadline, real: timer.deadline });
                    timer.repeat = Some(Repeat { schedule, left: left.map(|left| left.saturating_sub(1)) });
                    self.pending.push(timer);
                }
                Some(_) | None => {
                    room = room.saturating_sub(1);
                    answers.extend(self.close(std::iter::once((timer, expired))));
                }
            }
        }
        answers
    }

    /// 時刻の来て `floor` 以上過ぎたもののうち、過ぎてからの一番長いものの位置。
    fn latest(&self, now: Instants, floor: u64) -> Option<usize> {
        let (mut found, mut longest) = (None, 0);
        for (at, timer) in self.pending.iter().enumerate() {
            let current = timer.current(now);
            let late = current.saturating_sub(timer.deadline);
            if timer.deadline <= current && late >= floor && (found.is_none() || late > longest) {
                (found, longest) = (Some(at), late);
            }
        }
        found
    }

    /// `ended` を進めて、置く答えにする。
    fn close(&mut self, done: impl Iterator<Item = (Timer, i32)>) -> Vec<Completion> {
        let mut answers = Vec::new();
        for (timer, result) in done {
            self.ended = self.ended.wrapping_add(1);
            let hidden = timer.quiet && (result == 0 || timer.expiry_succeeds);
            if !hidden || timer.chain.is_some() {
                answers.push(Completion { hidden, ..timer.answer(result) });
            }
        }
        answers
    }

    /// `user_data` (`None` ならどれでも) の一番早く出した時間切れを取り消し、その答え (ECANCELED) を返す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: そのものは待たない @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    pub fn cancel(&mut self, user_data: Option<u64>) -> Option<Completion> {
        let at = self.pending.iter().position(|timer| user_data.is_none_or(|wanted| timer.user_data == wanted))?;
        Some(self.pending.remove(at).answer(failed(Errno::Canceled)))
    }

    /// `user_data` の一番早く出した時間切れの時計。
    #[must_use]
    pub fn clock(&self, user_data: u64) -> Option<Timebase> {
        self.pending.iter().find(|timer| timer.user_data == user_data).map(|timer| timer.clock)
    }

    /// `user_data` の一番早く出した時間切れの時刻を付け直す。数での終わりは無くなる。
    ///
    /// # 契約
    /// - 拒む: 無ければ偽
    /// - 後: `absolute` なら要求の時計の時刻 `time` に、そうでなければ今から `time` の後に終わる @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    pub fn rearm(&mut self, user_data: u64, time: Schedule, now: Instants) -> bool {
        let Some(at) = self.pending.iter().position(|timer| timer.user_data == user_data) else { return false };
        let mut timer = self.pending.remove(at);
        (timer.absolute, timer.deadline) = time.deadline(now);
        timer.remaining = None;
        if let Some(repeat) = &mut timer.repeat {
            repeat.schedule = time;
        }
        self.pending.push(timer);
        true
    }

    /// 一番早く時刻の来るまでの長さ。
    ///
    /// # 契約
    /// - 後: 時刻の過ぎたものがあれば 0 @test(sake-linux-core uring::tests::timing::timers_end_by_time_count_or_removal)
    #[must_use]
    pub fn soonest(&self, now: Instants) -> Option<u64> {
        self.pending.iter().map(|timer| timer.deadline.saturating_sub(timer.current(now))).min()
    }
}
