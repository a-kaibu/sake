//! POSIX のプロセスごとのタイマー (`timer_create`)。
//!
//! 時刻は起動からのナノ秒で、呼ぶ側が時計を読んで渡す。鳴ったタイマーは、シグナルが配られるまで次の時刻を持たない。
//! 配るときに、過ぎた回数 (overrun) を数えて掛け直す (Linux の `posixtimer_rearm`)。

use sake_ordered::BTreeMap;

use crate::signal::Signal;
use crate::timer::{Setting, Timer};

/// 時刻を測る時計。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measured {
    /// 壁時計 (`CLOCK_REALTIME`・`CLOCK_TAI`)。
    Wall,
    /// 単調な時計 (`CLOCK_MONOTONIC`)。
    Steady,
    /// 起動からの時計 (`CLOCK_BOOTTIME`)。読みは `Steady` と同じで、時刻の名前空間のずれが違う。
    Boot,
}

/// 鳴ったときの知らせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notify {
    /// 何も送らない (`SIGEV_NONE`)。
    Quiet,
    /// シグナルを送る。
    Signal {
        /// 送るシグナル。
        signal: Signal,
        /// siginfo の `si_value`。
        value: u64,
        /// 指したスレッド (`SIGEV_THREAD_ID`)。無ければプロセスへ。
        thread: Option<u32>,
    },
}

/// 次に鳴る様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// 止まっている。
    Off,
    /// この時刻に鳴る。
    Armed(u64),
    /// この時刻に鳴って、シグナルがまだ配られていない。
    Fired(u64),
}

/// タイマー一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    measured: Measured,
    notify: Notify,
    state: State,
    every: u64,
    /// 掛け直しの番号。古い番号のシグナルは捨てる。
    sequence: u32,
    /// 最後に配ったシグナルの overrun。
    overrun: u32,
}

/// シグナルがどのタイマーの、何度目の掛け直しのものか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// タイマーの番号。
    pub id: u32,
    /// 掛け直しの番号。
    pub sequence: u32,
}

/// 鳴ったタイマーが送るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firing {
    /// タイマーと掛け直し。
    pub stamp: Stamp,
    /// 送るシグナル。
    pub signal: Signal,
    /// `si_value`。
    pub value: u64,
    /// 指したスレッド。
    pub thread: Option<u32>,
}

/// overrun の上限 (`INT_MAX`)。
const MOST: u64 = 0x7FFF_FFFF;

/// プロセスのタイマーの表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    next: u32,
    list: BTreeMap<u32, Entry>,
}

impl Timers {
    /// タイマーを作る。`value` を知らせ方が持たない (`sigevent` が無い) ときは、呼ぶ側が番号を [`Timers::upcoming`] で知る。
    ///
    /// # 契約
    /// - 後: 返すのは作る前の [`Timers::upcoming`] で、そのタイマーは止まっている @test(sake-linux-core posix_timer::tests::a_timer_counts_and_rearms_on_delivery)
    pub fn create(&mut self, measured: Measured, notify: Notify) -> u32 {
        let id = self.next;
        self.next = id.wrapping_add(1) & 0x7FFF_FFFF;
        self.list.insert(id, Entry { measured, notify, state: State::Off, every: 0, sequence: 0, overrun: 0 });
        id
    }

    /// 次に作るタイマーの番号。
    #[must_use]
    pub const fn upcoming(&self) -> u32 {
        self.next
    }

    /// タイマー `id` を消す。在ったか。
    pub fn delete(&mut self, id: u32) -> bool {
        self.list.remove(&id).is_some()
    }

    /// タイマー `id` の測る時計。
    #[must_use]
    pub fn measured(&self, id: u32) -> Option<Measured> {
        self.list.get(&id).map(|entry| entry.measured)
    }

    /// 最後に配ったシグナルの overrun (`timer_getoverrun`)。
    #[must_use]
    pub fn overrun(&self, id: u32) -> Option<u32> {
        self.list.get(&id).map(|entry| entry.overrun)
    }

    /// 次に鳴るまでと間隔 (`timer_gettime`)。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら `None`
    /// - 後: 繰り返すタイマーの残りは 0 でなく間隔以下の範囲へ進め、一度だけのものは鳴った後は 0 @test(sake-linux-core posix_timer::tests::a_timer_counts_and_rearms_on_delivery)
    #[must_use]
    pub fn get(&self, id: u32, now: u64) -> Option<Setting> {
        let entry = self.list.get(&id)?;
        let every = entry.every;
        let value = match entry.state {
            State::Off => 0,
            State::Armed(at) | State::Fired(at) if at > now => at.saturating_sub(now),
            State::Armed(at) | State::Fired(at) => match now.saturating_sub(at).checked_rem(every) {
                Some(past) => every.saturating_sub(past),
                None => 0,
            },
        };
        Some(Setting { value, every })
    }

    /// 掛け直して、前の残りを返す (`timer_settime`)。`value` が 0 なら止める。配っていないシグナルは古くなる。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら `None`
    /// - 後: 返すのは直前の [`Timers::get`] @test(sake-linux-core posix_timer::tests::a_timer_counts_and_rearms_on_delivery)
    pub fn set(&mut self, id: u32, now: u64, Setting { value, every }: Setting) -> Option<Setting> {
        let before = self.get(id, now)?;
        let entry = self.list.get_mut(&id)?;
        entry.state = if value == 0 { State::Off } else { State::Armed(now.saturating_add(value)) };
        entry.every = if value == 0 { 0 } else { every };
        entry.sequence = entry.sequence.wrapping_add(1);
        entry.overrun = 0;
        Some(before)
    }

    /// 鳴る時刻を `late` だけ早める (過ぎた時刻を頼まれたタイマー)。過ぎた分は overrun に数える。
    ///
    /// # 契約
    /// - 後: 掛かっているタイマーの鳴る時刻は `late` だけ前 (0 より前にはならない) @test(sake-linux-core posix_timer::tests::a_time_already_passed_rings_at_once)
    pub fn overdue(&mut self, id: u32, late: u64) {
        if let Some(Entry { state: State::Armed(at), .. }) = self.list.get_mut(&id) {
            *at = at.saturating_sub(late);
        }
    }

    /// 鳴ったシグナルを、無視する動作が捨てた。一度だけのタイマーはそれで終わり、繰り返すものは受けることにすれば届く。
    ///
    /// # 契約
    /// - 後: 繰り返さないタイマーは止まる @test(sake-linux-core posix_timer::tests::an_ignored_signal_ends_a_single_timer)
    pub fn ignored(&mut self, id: u32) {
        if let Some(entry) = self.list.get_mut(&id).filter(|entry| entry.every == 0) {
            entry.state = State::Off;
        }
    }

    /// 次にシグナルを送る時刻のうち最も早いもの。
    #[must_use]
    pub fn deadline(&self) -> Option<u64> {
        self.list.values().filter_map(|entry| match (entry.state, entry.notify) {
            (State::Armed(at), Notify::Signal { .. }) => Some(at),
            (State::Armed(_), Notify::Quiet) | (State::Off | State::Fired(_), _) => None,
        }).min()
    }

    /// スレッド `thread` の順番に送るシグナル。時刻の来たタイマーは鳴った様子にする。鳴ってまだ配っていないものは、毎回含める (呼ぶ側が、残っていないものだけを送る)。
    ///
    /// # 契約
    /// - 後: プロセスへ送るタイマーと、`thread` を指すタイマーだけ @test(sake-linux-core posix_timer::tests::a_timer_counts_and_rearms_on_delivery)
    pub fn ring(&mut self, now: u64, thread: u32) -> Vec<Firing> {
        let mut fired = Vec::new();
        for (id, entry) in &mut self.list {
            let Notify::Signal { signal, value, thread: target } = entry.notify else { continue };
            if target.is_some_and(|target| target != thread) {
                continue;
            }
            match entry.state {
                State::Armed(at) if at <= now => entry.state = State::Fired(at),
                State::Fired(_) => {}
                State::Off | State::Armed(_) => continue,
            }
            fired.push(Firing { stamp: Stamp { id: *id, sequence: entry.sequence }, signal, value, thread: target });
        }
        fired
    }

    /// シグナルがまだ有効か (タイマーが在って、掛け直していない)。
    #[must_use]
    pub fn current(&self, Stamp { id, sequence }: Stamp) -> bool {
        self.list.get(&id).is_some_and(|entry| entry.sequence == sequence && matches!(entry.state, State::Fired(_)))
    }

    /// シグナルを配る。過ぎた回数を数えて、繰り返すなら次の区切りに掛け直す。
    ///
    /// # 契約
    /// - 拒む: 消したか掛け直したタイマーのシグナルなら `None`
    /// - 後: overrun は、鳴ってから配るまでに過ぎた間隔の数。次の時刻は `now` より後 @test(sake-linux-core posix_timer::tests::a_timer_counts_and_rearms_on_delivery)
    pub fn deliver(&mut self, Stamp { id, sequence }: Stamp, now: u64) -> Option<u32> {
        let entry = self.list.get_mut(&id).filter(|entry| entry.sequence == sequence)?;
        let State::Fired(at) = entry.state else { return None };
        let every = entry.every;
        let passed = now.saturating_sub(at).checked_div(every);
        // (繰り返さないものは止まり、過ぎた回数は無い)
        let (state, passed) = match passed {
            Some(passed) => (State::Armed(at.saturating_add(passed.saturating_add(1).saturating_mul(every))), passed.min(MOST)),
            None => (State::Off, 0),
        };
        entry.state = state;
        let [b0, b1, b2, b3, ..] = passed.to_le_bytes();
        entry.overrun = u32::from_le_bytes([b0, b1, b2, b3]);
        Some(entry.overrun)
    }
}

/// プロセスのタイマーの全て。写した子は、どれも持たない ([`Default`])。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alarms {
    /// 実時間のタイマー (`ITIMER_REAL`)。
    pub interval: Timer,
    /// `timer_create` のタイマー。
    pub posix: Timers,
}

impl Alarms {
    /// 次にシグナルを送る時刻のうち最も早いもの。
    #[must_use]
    pub fn deadline(&self) -> Option<u64> {
        self.interval.deadline().into_iter().chain(self.posix.deadline()).min()
    }

    /// 実行するファイルが入れ替わる。`timer_create` のタイマーは無くなり、実時間のタイマーは残る。
    ///
    /// # 契約
    /// - 後: `timer_create` のタイマーは無く、`ITIMER_REAL` は同じ @test(sake-linux-core posix_timer::tests::executing_drops_only_the_created_timers)
    pub fn execute(&mut self) {
        self.posix = Timers::default();
    }
}

#[cfg(test)]
mod tests;
