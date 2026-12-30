//! timeSetEvent の時計: 期限、知らせ方、時計のスレッドの一回分 (guest/mmtimer.golden・guest/mmevent.golden)。
//!
//! 時計は手続きを呼ぶか、イベントを立てる (TIME_CALLBACK_EVENT_SET) か、一瞬立てる (TIME_CALLBACK_EVENT_PULSE)。
//! イベントのハンドルは時計が鳴るときに調べ、イベントでなければ何も起こさない。手続きを呼ぶ時計は、呼んでいる間
//! [`Timers`] が覚えていて、その時計を消すと 0 を返し、TIME_KILL_SYNCHRONOUS の時計を他のスレッドから消すと
//! 手続きが戻るまで待つ。TIME_CALLBACK_EVENT_SET と PULSE の両方か 0x40・0x80 のある旗の時計は、鳴っても何もしない。

pub mod calls;
pub mod cases;
#[cfg(test)]
mod tests;

use kome::{Deadline, Duration, Instant, ObjectId, ProcessId, SignalOp, ThreadId};
use sake_kernel32_core::handles::{Handles, Object};
use sake_kernel32_core::wait::signals::{Signaling, Signals, pulse_event, set_event};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Handle;
use sake_winapi::step::Halt;

/// 期限の範囲 (ミリ秒)。
pub const PERIOD_MIN: u32 = 1;
/// 期限の範囲の終わり。
pub const PERIOD_MAX: u32 = 1_000_000;

/// 期限が来た時計の知らせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notify {
    /// 手続き (LPTIMECALLBACK) を呼ぶ。
    Call(u32),
    /// イベントを立てる。
    Set(Handle),
    /// 待っているスレッドを起こしてイベントを下ろす。
    Pulse(Handle),
    /// 何もしない。
    Silent,
}

/// 一つの時計。
#[derive(Clone, Copy, Debug, Save)]
pub struct Event {
    /// 次の期限。
    due: Instant,
    /// 周期 (一度だけなら `None`)。
    period: Option<Duration>,
    /// 知らせ方。
    notify: Notify,
    /// 手続きへ渡す値 (dwUser は番地の幅)。
    user: u64,
    /// 消すときに、呼んでいる手続きが戻るまで待つ (TIME_KILL_SYNCHRONOUS)。
    synchronous: bool,
}

/// 期限 `delay` ミリ秒の時間。
///
/// # 契約
/// - 拒む: 範囲の外の期限は `None`
/// - 後: ミリ秒の時間 @test(a_delay_in_range_is_that_many_milliseconds)
#[must_use]
pub fn span(delay: u32) -> Option<Duration> {
    (PERIOD_MIN..=PERIOD_MAX).contains(&delay).then(|| Duration::from_nanos(u64::from(delay).saturating_mul(1_000_000)))
}

/// 前に渡した時計の番号 `last` (初めは 0) の次の番号。
///
/// # 契約
/// - 拒む: 32 ビットを越えれば `None`
/// - 後: 次の番号は 0 にならない @test(a_timer_number_follows_the_last_one)
#[must_use]
pub const fn next_number(last: u32) -> Option<u32> {
    last.checked_add(1)
}

/// 今の時刻 `now` から `span` 後の期限。
///
/// # 契約
/// - 拒む: 期限が時計を越えれば `None`
/// - 後: 時刻に時間を足した期限 @test(a_due_time_follows_now)
#[must_use]
pub const fn due_after(now: Instant, span: Duration) -> Option<Instant> {
    now.checked_add(span)
}

/// 期限が来た時計の次の姿。
#[derive(Clone, Copy, Debug)]
enum Fired {
    /// 次の期限を持つ周期の時計。
    Again(Event),
    /// 一度だけの時計 (消す)。
    Once,
}

impl Event {
    /// 期限が来た時計の次の姿。
    ///
    /// # 契約
    /// - 拒む: 次の期限が時計を越えれば `None`
    /// - 後: 周期の時計は期限を周期だけ先へ、一度だけの時計は `Once` @test(a_periodic_timer_advances_by_its_period)
    #[must_use]
    fn fired(self) -> Option<Fired> {
        match self.period {
            Some(period) => self.due.checked_add(period).map(|due| Fired::Again(Event { due, ..self })),
            None => Some(Fired::Once),
        }
    }
}

/// 時計のスレッドと、その資源。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Service {
    /// 時計のスレッド。
    pub thread: ThreadId,
    /// 時計のスレッドを起こす印 (消費する)。
    pub wake: ObjectId,
    /// 呼んでいる手続きが無いあいだ立つ印 (消費しない)。
    pub idle: ObjectId,
}

/// 手続きを呼んでいる時計。
#[derive(Clone, Copy, Debug, Save)]
struct Running {
    /// 番号。
    id: u32,
    /// TIME_KILL_SYNCHRONOUS の時計。
    synchronous: bool,
    /// 呼んでいる間に消した。
    killed: bool,
}

/// プロセスのマルチメディアの時計。
#[derive(Debug, Default, Save)]
pub struct Timers {
    /// 時計の番号から時計へ。
    events: BTreeMap<u32, Event>,
    /// 最後に作った時計の番号。
    last: u32,
    /// 時計のスレッド (初めて時計を作るときに作る)。
    service: Option<Service>,
    /// 手続きを呼んでいる時計。
    running: Option<Running>,
}

/// 時計を消した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Killed {
    /// 消した。
    Now,
    /// 消した。呼んでいる手続きが戻るまで、この印を待ってから答える。
    After(ObjectId),
    /// その番号の時計は無い。
    Missing,
}

/// 時計のスレッドの一回分の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// 手続き `callback` を (番号 `id`, 0, `user`, 0, 0) で呼ぶ。
    Call {
        /// 手続き。
        callback: u32,
        /// 時計の番号。
        id: u32,
        /// 手続きへ渡す値。
        user: u64,
    },
    /// 次の期限まで (無ければ起こされるまで) 眠る。
    Sleep(Deadline),
}

/// 時計のスレッドが使う外。
pub struct World<'a> {
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// ゲストのメモリと kome。
    pub signals: &'a mut dyn Signals,
    /// 呼んだプロセス。
    pub process: ProcessId,
}

impl World<'_> {
    /// kome の印 `object` を `count` にする。
    fn mark(&mut self, object: ObjectId, count: u64) -> Result<(), Halt> {
        self.signals.kernel().signal(self.process, object, SignalOp::Set(count))?;
        Ok(())
    }

    /// 時計の知らせでイベントを合図する。イベントでないハンドルには何もしない。
    fn notify(&mut self, notify: Notify) -> Result<(), Halt> {
        let (handle, pulsed) = match notify {
            Notify::Set(handle) => (handle, false),
            Notify::Pulse(handle) => (handle, true),
            Notify::Call(_) | Notify::Silent => return Ok(()),
        };
        if matches!(self.handles.get(handle), Some(Object::Event(_))) {
            let state = Signaling { handles: self.handles, world: &mut *self.signals, process: self.process };
            // 状態を変える権利の無いハンドルは SetEvent の失敗で、時計には何も返らない。
            let _answer = if pulsed { pulse_event(state, (handle,))? } else { set_event(state, (handle,))? };
        }
        Ok(())
    }
}

impl Timers {
    /// 時計のスレッドと資源。
    #[must_use]
    pub const fn service(&self) -> Option<Service> {
        self.service
    }

    /// `thread` が時計のスレッドか。
    ///
    /// # 契約
    /// - 後: 時計のスレッドなら真 @test(only_the_service_thread_serves)
    #[must_use]
    pub fn serves(&self, thread: ThreadId) -> bool {
        self.service.is_some_and(|service| service.thread == thread)
    }

    /// 作った時計のスレッドを覚える。
    pub const fn started(&mut self, service: Service) {
        self.service = Some(service);
    }

    /// 時計を足して番号を返す。番号を使い切っていれば `None` で何も変えない。
    ///
    /// # 契約
    /// - 後: 番号は前の番号の次 @test(killing_follows_the_model)
    fn add(&mut self, event: Event) -> Option<u32> {
        let id = next_number(self.last)?;
        self.last = id;
        self.events.insert(id, event);
        Some(id)
    }

    /// 時計 `id` をスレッド `caller` が消す。
    ///
    /// # 契約
    /// - 後: 時計があるか、手続きを呼んでいてまだ消していなければ消す。時計のスレッドを作った後の 0 は消したことになる @test(killing_follows_the_model) @test(sake::guests mmevent::the_default_host_matches_windows)
    pub fn kill(&mut self, id: u32, caller: ThreadId) -> Killed {
        let removed = self.events.remove(&id).is_some();
        let service = self.service;
        let running = self.running.as_mut().filter(|running| running.id == id && !running.killed);
        match (running, service) {
            (Some(running), Some(service)) => {
                running.killed = true;
                if running.synchronous && service.thread != caller { Killed::After(service.idle) } else { Killed::Now }
            }
            // Windows 実機は、時計のスレッドを作った後の番号 0 に TIMERR_NOERROR を返す。
            (_, service) => {
                if removed || (id == 0 && service.is_some()) {
                    Killed::Now
                } else {
                    Killed::Missing
                }
            }
        }
    }

    /// 時計のスレッドの一回分。前に呼んだ手続きは戻っている。期限の来た時計を早い順に鳴らし、手続きを呼ぶ
    /// 時計に当たるか、期限の来た時計が無くなるまで進める。
    ///
    /// # Errors
    ///
    /// kome の失敗か、次の期限が時計を越える。
    ///
    /// # 契約
    /// - 後: 手続きの呼び出しか、次の期限までの眠り @test(a_turn_rings_the_timers_that_are_due) @test(sake::guests mmevent::the_default_host_matches_windows)
    pub fn turn(&mut self, mut world: World<'_>, now: Instant) -> Result<Turn, Halt> {
        if let (Some(_), Some(service)) = (self.running.take(), self.service) {
            world.mark(service.idle, 1)?;
        }
        loop {
            let earliest = self.events.iter().min_by_key(|(id, event)| (event.due, **id)).map(|(id, event)| (*id, *event));
            let Some((id, event)) = earliest else { return Ok(Turn::Sleep(Deadline::Never)) };
            if event.due > now {
                return Ok(Turn::Sleep(Deadline::At(event.due)));
            }
            match event.fired().ok_or(Halt::Broken(sake_core::end::Broken::State("時計の次の期限")))? {
                Fired::Again(next) => {
                    self.events.insert(id, next);
                }
                Fired::Once => {
                    self.events.remove(&id);
                }
            }
            if let Notify::Call(callback) = event.notify {
                self.running = Some(Running { id, synchronous: event.synchronous, killed: false });
                if let Some(service) = self.service {
                    world.mark(service.idle, 0)?;
                }
                return Ok(Turn::Call { callback, id, user: event.user });
            }
            world.notify(event.notify)?;
        }
    }
}
