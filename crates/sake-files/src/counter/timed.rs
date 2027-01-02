//! 時刻の口の操作。

use core::cell::LazyCell;

use super::{Alarm, Arming, Counter, Moment, Remaining, Timeline};
use crate::interest::Side;
use crate::store::Store;
use crate::table::{Status, Target};
use crate::{Answer, Files, Refusal};

impl<S: Store> Files<S> {
    /// 掛かっていない時刻の口を、空いている記述子に開く。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 掛かっていない口の記述子 @test(descriptor_timers_match_linux)
    pub fn alarm(&mut self, clock: Timeline, status: Status, close_on_exec: bool) -> Answer<i32> {
        self.table.counter(Counter::Alarm(Alarm::new(clock)), status, close_on_exec)
    }

    /// 時刻の口 `fd` を作ったときの時計。
    ///
    /// # 契約
    /// - 拒む: [`Files::arm`] と同じ
    /// - 後: 作ったときに渡した時計 @test(namespaces_look_like_linux)
    pub fn alarm_timeline(&mut self, fd: i32) -> Answer<Timeline> {
        Ok(self.alarm_mut(fd)?.clock())
    }

    /// 時刻の口を掛け直して、前の残りを返す。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、時刻の口でなければ `Refusal::Invalid`
    /// - 後: 掛け方の通りで、読まれていない数は無い @test(descriptor_timers_match_linux)
    pub fn arm(&mut self, fd: i32, now: Moment, arming: Arming) -> Answer<Remaining> {
        Ok(self.alarm_mut(fd)?.arm(now, arming))
    }

    /// 時刻の口の、次の時刻までの残り。
    ///
    /// # 契約
    /// - 拒む: [`Files::arm`] と同じ
    /// - 後: 残りと間隔 @test(descriptor_timers_match_linux)
    pub fn remaining(&mut self, fd: i32, now: Moment) -> Answer<Remaining> {
        Ok(self.alarm_mut(fd)?.remaining(now))
    }

    /// 全ての時刻の口の、来た時刻を数える。数の増えた口があれば、見張る epoll を起こして真。
    ///
    /// # 契約
    /// - 後: 時刻の過ぎた口は読める @test(descriptor_timers_match_linux)
    /// - 後: 時刻の口が無ければ、時計を読まない @test(a_clock_is_read_only_for_timer_descriptors)
    pub fn pass_alarms<F: FnOnce() -> Moment>(&mut self, clock: F) -> bool {
        let now = LazyCell::new(clock);
        let mut passed = Vec::new();
        for (id, counter) in &mut self.table.counters {
            if let Counter::Alarm(alarm) = counter
                && alarm.pass(*now)
            {
                passed.push(*id);
            }
        }
        let any = !passed.is_empty();
        for id in passed {
            self.table.wake(id, Side::Both, 0x1);
        }
        any
    }

    /// 掛かっている時刻の口の、一番早い時刻 (戻らない時計の読み)。
    ///
    /// # 契約
    /// - 後: 掛かっている口が無ければ `None` @test(descriptor_timers_match_linux)
    /// - 後: 時刻の口が無ければ、時計を読まない @test(a_clock_is_read_only_for_timer_descriptors)
    #[must_use]
    pub fn next_alarm<F: FnOnce() -> Moment>(&self, clock: F) -> Option<u64> {
        let now = LazyCell::new(clock);
        let mut next: Option<u64> = None;
        for counter in self.table.counters.values() {
            if let Counter::Alarm(alarm) = counter
                && let Some(at) = alarm.deadline(*now)
            {
                next = match next {
                    Some(earlier) if earlier <= at => Some(earlier),
                    Some(_) | None => Some(at),
                };
            }
        }
        next
    }

    fn alarm_mut(&mut self, fd: i32) -> Answer<&mut Alarm> {
        let Target::Counter(id) = self.table.description(fd)?.target else { return Err(Refusal::Invalid.into()) };
        match self.table.counter_mut(id)? {
            Counter::Alarm(alarm) => Ok(alarm),
            Counter::Event { .. } | Counter::Signals { .. } => Err(Refusal::Invalid.into()),
        }
    }
}
