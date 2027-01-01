//! 数を数える口 (Linux の eventfd): 書いた数を足し、読むと取り出す。

use sake_net_core::local::Ready;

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
pub(crate) struct Counter {
    count: u64,
    counting: Counting,
}

impl Counter {
    /// `initial` を持つ口。
    pub(crate) const fn new(initial: u64, counting: Counting) -> Counter {
        Counter { count: initial, counting }
    }

    /// 取り出した数。持っている数が 0 なら `Refusal::WouldBlock`。
    pub(crate) fn take(&mut self) -> Result<u64, Refusal> {
        let taken = match self.counting {
            Counting::Whole => self.count,
            Counting::One => self.count.min(1),
        };
        if taken == 0 {
            return Err(Refusal::WouldBlock);
        }
        self.count = self.count.saturating_sub(taken);
        Ok(taken)
    }

    /// `value` を足す。`u64::MAX` は `Refusal::Invalid`、足すと持てる数を超えるなら `Refusal::WouldBlock`。
    pub(crate) const fn add(&mut self, value: u64) -> Result<(), Refusal> {
        if value > MOST {
            return Err(Refusal::Invalid);
        }
        match self.count.checked_add(value) {
            Some(count) if count <= MOST => {
                self.count = count;
                Ok(())
            }
            Some(_) | None => Err(Refusal::WouldBlock),
        }
    }

    /// 輪の知らせの 1 を足す。数が `u64::MAX` になるなら足さずに `false`。
    pub(crate) const fn signal(&mut self) -> bool {
        if self.count >= MOST {
            return false;
        }
        self.count = self.count.saturating_add(1);
        true
    }

    /// 待たずにできること。数があれば読め、1 を足せれば書ける。
    pub(crate) const fn ready(self) -> Ready {
        Ready { read: self.count > 0, write: self.count < MOST, ended: false, unread: false, banded: false, shut: false, urgent: false }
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
        self.counter_number(fd)?;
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
