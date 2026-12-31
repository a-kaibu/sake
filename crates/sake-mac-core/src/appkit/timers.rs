//! 主の実行ループの `NSTimer`: いつ鳴るか、鳴った後どうなるか。時刻は呼ぶ側の単調時計のナノ秒。
//!
//! macOS 26 の記録 (`guest/mac/golden/appkit-timer.stdout`)。

use core::num::NonZeroU64;
use core::time::Duration;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

/// 間隔が 0 以下のときの間隔 (0.1 ミリ秒。`NSTimer` の決まり)。
const SHORTEST: NonZeroU64 = NonZeroU64::MIN.saturating_add(99_999);

/// タイマーを作るときに決まるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 間隔 (ナノ秒)。
    interval: NonZeroU64,
    /// `userInfo`。
    pub info: u64,
    /// 送る相手。
    pub target: u64,
    /// 送るセレクタ。
    pub selector: u64,
    /// 繰り返すか。
    pub repeats: bool,
}

/// `seconds` 秒を、タイマーの間隔にする。
///
/// # 契約
/// - 拒む: 数でないものと長すぎる間隔は `None` @test(sake-mac-core appkit::timers::tests::an_interval_is_the_seconds_given)
/// - 後: 0 以下は 0.1 ミリ秒 @test(sake-mac-core appkit::timers::tests::an_interval_is_the_seconds_given)
#[must_use]
pub fn interval(seconds: f64) -> Option<Interval> {
    if seconds <= 0.0 {
        return Some(Interval(SHORTEST));
    }
    let span = Duration::try_from_secs_f64(seconds).ok()?;
    let nanos = u64::try_from(span.as_nanos()).ok()?;
    // (1 ナノ秒より短い間隔は、最も短い間隔にする)
    Some(Interval(NonZeroU64::new(nanos).absent(Absent::Omitted, SHORTEST)))
}

/// タイマーの間隔 (0 でないナノ秒)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval(NonZeroU64);

/// 一つのタイマー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// 作るときに決まったもの。
    pub plan: Plan,
    /// 次に鳴る時。
    fire: u64,
    /// 実行ループに足した。
    added: bool,
    /// 共通のモードに足した (パネルが走っている間も鳴る)。
    common: bool,
    /// 止めていない。
    valid: bool,
}

impl Timer {
    /// `isValid`。
    #[must_use]
    pub const fn valid(self) -> bool {
        self.valid
    }

    /// `timeInterval`: 繰り返さないタイマーは 0。
    ///
    /// # 契約
    /// - 後: 繰り返すなら間隔の秒 @test(sake-mac-core appkit::timers::tests::an_interval_is_the_seconds_given)
    #[must_use]
    pub const fn seconds(self) -> f64 {
        if self.plan.repeats { Duration::from_nanos(self.plan.interval.get()).as_secs_f64() } else { 0.0 }
    }
}

/// 作るタイマー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Making {
    /// オブジェクトの番地。
    pub at: u64,
    /// 間隔。
    pub interval: Interval,
    /// `userInfo`。
    pub info: u64,
    /// 送る相手。
    pub target: u64,
    /// 送るセレクタ。
    pub selector: u64,
    /// 繰り返すか。
    pub repeats: bool,
    /// 今の時刻。
    pub now: u64,
}

/// 動作の戻ったタイマー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rung {
    /// タイマーの番地。
    pub at: u64,
    /// 戻った時刻。
    pub now: u64,
}

/// 全てのタイマー。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    all: BTreeMap<u64, Timer>,
}

impl Timers {
    /// タイマーを作る。最初に鳴るのは、作った時から間隔の後。
    ///
    /// # 契約
    /// - 後: 止めていない、実行ループに足していないタイマー @test(sake-mac-core appkit::timers::tests::only_an_added_timer_fires)
    pub fn make(&mut self, making: Making) {
        let Making { at, interval: Interval(interval), info, target, selector, repeats, now } = making;
        let plan = Plan { interval, info, target, selector, repeats };
        self.all.insert(at, Timer { plan, fire: now.saturating_add(interval.get()), added: false, common: false, valid: true });
    }

    /// `at` のタイマー。
    #[must_use]
    pub fn get(&self, at: u64) -> Option<Timer> {
        self.all.get(&at).copied()
    }

    /// 実行ループに足す。今足したなら `true` (足し済みと止めたものは変わらない)。
    ///
    /// # 契約
    /// - 拒む: タイマーでない番地は `None` @test(sake-mac-core appkit::timers::tests::only_an_added_timer_fires)
    /// - 後: 二度目は `false` @test(sake-mac-core appkit::timers::tests::only_an_added_timer_fires)
    pub fn add(&mut self, at: u64) -> Option<bool> {
        let timer = self.all.get_mut(&at)?;
        let fresh = timer.valid && !timer.added;
        timer.added |= fresh;
        Some(fresh)
    }

    /// 共通のモードに足す。`add` と同じ答え。
    ///
    /// # 契約
    /// - 後: パネルが走っている間も鳴る @test(sake-mac-core appkit::timers::tests::only_common_timers_fire_while_a_panel_runs)
    pub fn add_common(&mut self, at: u64) -> Option<bool> {
        let fresh = self.add(at)?;
        if let Some(timer) = self.all.get_mut(&at) {
            timer.common = true;
        }
        Some(fresh)
    }

    /// 止める。足してあったものを今止めたなら `true`。
    ///
    /// # 契約
    /// - 拒む: タイマーでない番地は `None` @test(sake-mac-core appkit::timers::tests::only_an_added_timer_fires)
    /// - 後: 止めたタイマーは鳴らない @test(sake-mac-core appkit::timers::tests::only_an_added_timer_fires)
    pub fn invalidate(&mut self, at: u64) -> Option<bool> {
        let timer = self.all.get_mut(&at)?;
        let held = timer.valid && timer.added;
        timer.valid = false;
        Some(held)
    }

    /// 足してあって止めていないタイマーのうち、一番早い時と番地。
    fn soonest(&self, modal: bool) -> Option<(u64, u64)> {
        let mut soonest: Option<(u64, u64)> = None;
        for (&at, timer) in &self.all {
            if timer.valid && timer.added && (timer.common || !modal) && soonest.is_none_or(|(fire, _)| timer.fire < fire) {
                soonest = Some((timer.fire, at));
            }
        }
        soonest
    }

    /// 次に鳴る時。
    #[must_use]
    pub fn deadline(&self) -> Option<u64> {
        self.soonest(false).map(|(fire, _)| fire)
    }

    /// パネルが走っている間に次に鳴る時。
    #[must_use]
    pub fn deadline_modal(&self) -> Option<u64> {
        self.soonest(true).map(|(fire, _)| fire)
    }

    /// `now` に鳴る、一番早い時のタイマー。
    ///
    /// # 契約
    /// - 後: 鳴る時が `now` 以前のもののうち一番早いもの @test(sake-mac-core appkit::timers::tests::the_earliest_due_timer_fires_first)
    #[must_use]
    pub fn due(&self, now: u64) -> Option<u64> {
        self.due_in(now, false)
    }

    /// パネルが走っている間の [`Timers::due`]。
    #[must_use]
    pub fn due_modal(&self, now: u64) -> Option<u64> {
        self.due_in(now, true)
    }

    fn due_in(&self, now: u64, modal: bool) -> Option<u64> {
        match self.soonest(modal) {
            Some((fire, at)) if fire <= now => Some(at),
            Some(_) | None => None,
        }
    }

    /// `at` のタイマーの動作が戻った。繰り返さないものは止め、繰り返すものは元の刻みの `now` より後の時に鳴る
    /// (過ぎた分は鳴らさない)。止めて手放すことになったら `true`。
    ///
    /// # 契約
    /// - 後: 次に鳴る時は `now` より後で、最初の時から間隔の整数倍 @test(sake-mac-core appkit::timers::tests::a_late_timer_keeps_its_beat)
    pub fn fired(&mut self, rung: Rung) -> bool {
        let Rung { at, now } = rung;
        let Some(timer) = self.all.get_mut(&at).filter(|timer| timer.valid) else { return false };
        if !timer.plan.repeats {
            timer.valid = false;
            return timer.added;
        }
        let late = now.saturating_sub(timer.fire);
            let beats = (late / timer.plan.interval).saturating_add(1);
        timer.fire = timer.fire.saturating_add(beats.saturating_mul(timer.plan.interval.get()));
        false
    }

    /// `at` のオブジェクトを返したので、忘れる。
    pub fn forget(&mut self, at: u64) {
        self.all.remove(&at);
    }
}

#[cfg(test)]
mod tests;
