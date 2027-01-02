//! 時刻の来た数を数える口 (Linux の timerfd)。時刻は呼ぶ側が時計を読んで渡す。

/// 時刻を決める時計。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timeline {
    /// 起動からの、戻らない時計。長さで掛けたものは、いつもこれで数える。
    Steady,
    /// 起動からの、止まっている間も進む時計 (`CLOCK_BOOTTIME`)。読みは `Steady` と同じで、時刻の名前空間のずれが違う。
    Boot,
    /// 1970 年からの時計。時刻で掛けた `CLOCK_REALTIME` のもの。
    Wall,
}

/// 二つの時計の今の読み (ナノ秒)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// 戻らない時計。
    pub steady: u64,
    /// 1970 年からの時計。
    pub wall: u64,
}

impl Moment {
    /// 時計 `timeline` の読み。
    const fn on(self, timeline: Timeline) -> u64 {
        match timeline {
            Timeline::Steady | Timeline::Boot => self.steady,
            Timeline::Wall => self.wall,
        }
    }
}

/// 掛け方。`value` が 0 なら止める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arming {
    /// 次の時刻。
    pub due: Due,
    /// その後の間隔 (ナノ秒)。0 なら一度だけ。
    pub every: u64,
}

/// 次の時刻の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// 掛けない。
    Never,
    /// 今からの長さ (ナノ秒)。
    After(u64),
    /// 口の時計の読み。
    At(u64),
}

/// 次の時刻までの残りと、間隔 (ナノ秒)。掛かっていなければ残りは 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Remaining {
    /// 次の時刻まで。
    pub value: u64,
    /// その後の間隔。
    pub every: u64,
}

/// 時刻の口の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Alarm {
    /// 時刻で掛けるときの時計。
    clock: Timeline,
    next: Option<(Timeline, u64)>,
    every: u64,
    /// 来てから読まれていない時刻の数。
    ticks: u64,
}

impl Alarm {
    /// 時刻を `clock` で掛ける、掛かっていない口。
    pub(crate) const fn new(clock: Timeline) -> Alarm {
        Alarm { clock, next: None, every: 0, ticks: 0 }
    }

    /// 時刻で掛けるときの時計。
    pub(crate) const fn clock(&self) -> Timeline {
        self.clock
    }

    /// 掛け直して、前の残りを返す。読まれていない数は捨てる。
    ///
    /// # 契約
    /// - 後: 返すのは直前の [`Alarm::remaining`] で、読まれていない数は 0 @test(counter::tests::an_alarm_counts_every_passed_time)
    pub(crate) fn arm(&mut self, now: Moment, Arming { due, every }: Arming) -> Remaining {
        let before = self.remaining(now);
        let next = match due {
            Due::Never => None,
            Due::After(span) => Some((Timeline::Steady, now.steady.saturating_add(span))),
            Due::At(at) => Some((self.clock, at)),
        };
        *self = Alarm { next, every, ticks: 0, ..*self };
        before
    }

    /// 次の時刻までの残り。
    pub(crate) fn remaining(mut self, now: Moment) -> Remaining {
        self.pass(now);
        // (掛かっていなければ残りは 0)
        let value = match self.next {
            Some((timeline, at)) => at.saturating_sub(now.on(timeline)),
            None => 0,
        };
        Remaining { value, every: self.every }
    }

    /// 来た時刻を数える。数が増えれば真。
    ///
    /// # 契約
    /// - 後: 過ぎた時刻の数だけ増え、次の時刻は今より後か、無い @test(counter::tests::an_alarm_counts_every_passed_time)
    pub(crate) fn pass(&mut self, now: Moment) -> bool {
        let Some((timeline, at)) = self.next else { return false };
        let reading = now.on(timeline);
        let Some(late) = reading.checked_sub(at) else { return false };
        let (passed, next) = match late.checked_div(self.every).zip(late.checked_rem(self.every)) {
            Some((whole, rest)) => (whole.saturating_add(1), Some((timeline, reading.saturating_add(self.every.saturating_sub(rest))))),
            None => (1, None),
        };
        self.next = next;
        self.ticks = self.ticks.saturating_add(passed);
        true
    }

    /// 次の時刻の、戻らない時計の読み。
    pub(crate) const fn deadline(self, now: Moment) -> Option<u64> {
        match self.next {
            None => None,
            Some((timeline, at)) => Some(now.steady.saturating_add(at.saturating_sub(now.on(timeline)))),
        }
    }

    /// 読まれていない数。
    pub(crate) const fn ticks(self) -> u64 {
        self.ticks
    }

    /// 読まれていない数を取り出す。
    pub(crate) const fn take(&mut self) -> u64 {
        let taken = self.ticks;
        self.ticks = 0;
        taken
    }
}
