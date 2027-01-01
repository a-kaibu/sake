//! 数を数える口 (Linux の eventfd と timerfd): 書いた数か来た時刻の数を足し、読むと取り出す。

mod alarm;
mod timed;

pub use alarm::{Arming, Due, Moment, Remaining, Timeline};
pub(crate) use alarm::Alarm;

use sake_net_core::local::Ready;

use crate::descriptors::Unnamed;
use crate::interest::Side;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::{Answer, Case, Failure, Files, Refusal};

/// 持てる最も大きい数。
const MOST: u64 = u64::MAX - 1;

/// 読み書き一つの長さ。
pub(crate) const COUNT_LEN: usize = 8;

/// 読みで取り出す分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// 持っている数の全て。
    Whole,
    /// 1 ずつ (`EFD_SEMAPHORE`)。
    One,
}

/// 数を数える口の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Counter {
    /// 書いた数を足すもの (eventfd)。
    Event {
        /// 持っている数。
        count: u64,
        /// 読みで取り出す分。
        counting: Counting,
    },
    /// 時刻の来た数を足すもの (timerfd)。
    Alarm(Alarm),
}

impl Counter {
    /// `initial` を持つ口。
    pub(crate) const fn new(initial: u64, counting: Counting) -> Counter {
        Counter::Event { count: initial, counting }
    }

    /// `/proc/self/fd` に出る種類。
    pub(crate) const fn unnamed(self) -> Unnamed {
        match self {
            Counter::Event { .. } => Unnamed::Counter,
            Counter::Alarm(_) => Unnamed::Alarm,
        }
    }

    /// 取り出した数。持っている数が 0 なら `Refusal::WouldBlock`。
    pub(crate) fn take(&mut self) -> Result<u64, Refusal> {
        let taken = match self {
            Counter::Event { count, counting } => {
                let taken = match counting {
                    Counting::Whole => *count,
                    Counting::One => (*count).min(1),
                };
                *count = count.saturating_sub(taken);
                taken
            }
            Counter::Alarm(alarm) => alarm.take(),
        };
        if taken == 0 { Err(Refusal::WouldBlock) } else { Ok(taken) }
    }

    /// `value` を足す。時刻の口と `u64::MAX` は `Refusal::Invalid`、足すと持てる数を超えるなら `Refusal::WouldBlock`。
    pub(crate) const fn add(&mut self, value: u64) -> Result<(), Refusal> {
        let Counter::Event { count, .. } = self else { return Err(Refusal::Invalid) };
        if value > MOST {
            return Err(Refusal::Invalid);
        }
        match count.checked_add(value) {
            Some(sum) if sum <= MOST => {
                *count = sum;
                Ok(())
            }
            Some(_) | None => Err(Refusal::WouldBlock),
        }
    }

    /// 輪の知らせの 1 を足す。数が `u64::MAX` になるなら足さずに `false`。時刻の口には足せない。
    pub(crate) const fn signal(&mut self) -> bool {
        match self {
            Counter::Event { count, .. } if *count < MOST => {
                *count = count.saturating_add(1);
                true
            }
            Counter::Event { .. } | Counter::Alarm(_) => false,
        }
    }

    /// 待たずにできること。数があれば読め、足すものは 1 を足せれば書ける。
    pub(crate) const fn ready(self) -> Ready {
        let (read, write) = match self {
            Counter::Event { count, .. } => (count > 0, count < MOST),
            Counter::Alarm(alarm) => (alarm.ticks() > 0, false),
        };
        Ready { read, write, ended: false, unread: false, banded: false, shut: false, urgent: false }
    }
}

impl<S: Store> Files<S> {
    /// 数を数える口を、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 持っている数は `initial` @test(event_counters_match_linux)
    pub fn counter(&mut self, initial: u32, counting: Counting, status: Status, close_on_exec: bool) -> Answer<i32> {
        self.table.counter(Counter::new(u64::from(initial), counting), status, close_on_exec)
    }

    /// 記述子が数を数える口か。
    #[must_use]
    pub fn counts(&self, fd: i32) -> bool {
        self.counter_number(fd).is_ok()
    }

    /// 記述子が、数を書いて足せる口 (eventfd) か。
    #[must_use]
    pub fn adds(&self, fd: i32) -> bool {
        self.counter_number(fd).and_then(|id| self.table.counter_state(id)).is_ok_and(|counter| matches!(counter, Counter::Event { .. }))
    }

    /// 数を取り出す。
    ///
    /// # 契約
    /// - 拒む: 数を数える口でなければ `Refusal::Invalid`、持っている数が 0 なら `Refusal::WouldBlock`
    /// - 後: 取り出した数。1 ずつの口なら 1 @test(event_counters_match_linux)
    pub fn take_count(&mut self, fd: i32) -> Answer<u64> {
        let id = self.counter_number(fd)?;
        let taken = self.table.counter_mut(id)?.take()?;
        self.table.wake(id, Side::Both, 0x4);
        Ok(taken)
    }

    /// 数を足す。
    ///
    /// # 契約
    /// - 拒む: 数を数える口でないか `value` が `u64::MAX` なら `Refusal::Invalid`、持てる数を超えるなら `Refusal::WouldBlock`
    /// - 後: 持っている数が `value` だけ増える @test(event_counters_match_linux)
    pub fn add_count(&mut self, fd: i32, value: u64) -> Answer<()> {
        let id = self.counter_number(fd)?;
        self.table.counter_mut(id)?.add(value)?;
        self.table.wake(id, Side::Both, 0x1);
        Ok(())
    }

    /// 記述子 `fd` の指す、数を数える口の開いたものを持つ。放すのは [`Files::unhold`]。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、数を数える口でなければ `Refusal::Invalid`
    /// - 後: 持った開いたものの番号 @test(uring::rings_signal_event_counters_like_linux)
    pub fn hold_counter(&mut self, fd: i32) -> Answer<u64> {
        // (開いていない記述子と、数を数える口でないものは、足せない口より先に分ける)
        let id = self.counter_number(fd)?;
        if !matches!(self.table.counter_state(id)?, Counter::Event { .. }) {
            return Err(Refusal::Invalid.into());
        }
        let description = self.description_number(fd)?;
        self.hold(description)?;
        Ok(description)
    }

    /// 持っている数を数える口に 1 を足して、待つ側を起こす。
    ///
    /// # 契約
    /// - 拒む: 持っていなければ `Failure::Broken`、数が `u64::MAX` になるなら `Failure::Unmeasured`
    /// - 後: 持っている数が 1 増える @test(uring::rings_signal_event_counters_like_linux) @test(signals::a_held_counter_counts_signals)
    pub fn signal_counter(&mut self, description: u64) -> Answer<()> {
        let Some(Target::Counter(id)) = self.table.lent(description).map(|held| held.target) else { return Err(Failure::Broken("知らせる口が無い")) };
        if !self.table.counter_mut(id)?.signal() {
            return Err(Failure::Unmeasured(Case::FullCounter));
        }
        self.table.wake(id, Side::Both, 0x1);
        Ok(())
    }

    fn counter_number(&self, fd: i32) -> Answer<u64> {
        match self.table.description(fd)?.target {
            Target::Counter(id) => Ok(id),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Terminal { .. } => Err(Refusal::Invalid.into()),
        }
    }
}

#[cfg(test)]
mod tests;
