//! timeSetEvent と timeKillEvent の処理。

use kome::{Deadline, Instant, ProcessId, SignalOp, ThreadId, WaitMode};
use sake_kernel32_core::wait::signals::Signals;
use sake_save::Save;
use sake_winapi::args::{Flags, Handle, Millis, TimerNumber};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::wait::{Signals as Waited, Wait, Woken};

use super::cases::TimerCase;
use super::{Event, Killed, Notify, Service, Timers, due_after, span};

/// 成功 (TIMERR_NOERROR)。
pub const TIMERR_NOERROR: u32 = 0;
/// 範囲の外の分解能か、作れない時計 (TIMERR_NOCANDO)。
pub const TIMERR_NOCANDO: u32 = 97;

/// 周期の時計 (TIME_PERIODIC)。
const TIME_PERIODIC: u32 = 0x1;
/// TIME_CALLBACK_EVENT_SET。
const EVENT_SET: u32 = 0x10;
/// TIME_CALLBACK_EVENT_PULSE。
const EVENT_PULSE: u32 = 0x20;
/// 知らせ方を決めるビット。
const NOTIFICATION: u32 = 0xF0;
/// TIME_KILL_SYNCHRONOUS。
const KILL_SYNCHRONOUS: u32 = 0x100;

/// 知らせ方の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// 手続きを呼ぶ。
    Call,
    /// イベントを立てる。
    Set,
    /// イベントを一瞬立てる。
    Pulse,
    /// 何もしない (TIME_CALLBACK_EVENT_SET と PULSE の両方か、0x40・0x80 のある旗)。
    Silent,
}

impl Way {
    /// 手続きかイベントのハンドルを渡す、番地の幅の引数 `value` の知らせ方。ハンドルは下の 32 ビット (x64 の擬似ハンドルは
    /// 符号を広げた値)、手続きは 4 GiB を超えれば、呼べない番地 (すべて 1) にする。
    const fn of(self, value: u64) -> Notify {
        let [first, second, third, fourth, ..] = value.to_le_bytes();
        let word = u32::from_le_bytes([first, second, third, fourth]);
        match self {
            Self::Call => Notify::Call(if value > 0xFFFF_FFFF { u32::MAX } else { word }),
            Self::Set => Notify::Set(Handle(word)),
            Self::Pulse => Notify::Pulse(Handle(word)),
            Self::Silent => Notify::Silent,
        }
    }
}

/// timeSetEvent の受ける旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Taken {
    /// 知らせ方。
    way: Way,
    /// 周期の時計。
    periodic: bool,
    /// TIME_KILL_SYNCHRONOUS。
    synchronous: bool,
}

/// 旗 `flags` を読む。Windows が 0 を返す旗は `None`。
///
/// # 契約
/// - 後: TIME_PERIODIC・0x10・0x20・0x40・0x80・TIME_KILL_SYNCHRONOUS の外のビットがあれば `None`。知らせ方の 4 ビットは、
///   0 なら手続き、0x10 ならイベントを立てる、0x20 なら一瞬立てる、他は何もしない @test(flags_are_read_as_measured)
const fn flagged(flags: u32) -> Option<Taken> {
    if flags & !(TIME_PERIODIC | NOTIFICATION | KILL_SYNCHRONOUS) != 0 {
        return None;
    }
    let way = match flags & NOTIFICATION {
        0 => Way::Call,
        EVENT_SET => Way::Set,
        EVENT_PULSE => Way::Pulse,
        _ => Way::Silent,
    };
    Some(Taken { way, periodic: flags & TIME_PERIODIC != 0, synchronous: flags & KILL_SYNCHRONOUS != 0 })
}

/// 時計のスレッドを作る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn;

impl Ask for Spawn {
    type Reply = Service;
}

/// timeSetEvent の引数。
pub type SetArgs = (Millis, Millis, SizeT, SizeT, Flags);

/// timeSetEvent の借りる状態。
pub struct Setting<'a> {
    /// 時計。
    pub timers: &'a mut Timers,
    /// ゲストのメモリと kome。
    pub signals: &'a mut dyn Signals,
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// 今の時刻。
    pub now: Instant,
}

/// 時計のスレッドを作った後に足す時計。
#[derive(Clone, Copy, Debug, Save)]
pub struct Waiting {
    /// 作る時計。
    event: Event,
}

impl Setting<'_> {
    /// `event` を足し、時計のスレッドを起こして、番号を答える。
    fn add(self, event: Event) -> Result<Step<Spawn, Waiting>, Halt> {
        let Some(service) = self.timers.service() else { return Ok(Step::Ask(Spawn, Waiting { event })) };
        let id = self.timers.add(event).ok_or(Halt::Refused(TimerCase::ClockOverflow.into()))?;
        self.signals.kernel().signal(self.process, service.wake, SignalOp::Set(1))?;
        Ok(Step::Done(Answer::new(id)))
    }
}

/// `timeSetEvent(期限, 分解能, 手続きかイベント, 値, 旗)`。
///
/// # 契約
/// - 拒む: 2^32 個目の時計
/// - 後: 期限 (1 から 1000000 ミリ秒) の後に知らせる時計の番号 (0 でない)。範囲の外の期限と、受けない旗は 0。分解能は見ない @test(sake::guests mmtimer::the_default_host_matches_windows) @test(sake::guests mmevent::the_default_host_matches_windows)
pub struct TimeSetEvent;

impl Operation for TimeSetEvent {
    type Args = SetArgs;
    type State<'a> = Setting<'a>;
    type Ask = Spawn;
    type Next = Waiting;

    fn start(state: Setting<'_>, (delay, _resolution, callback, user, flags): SetArgs) -> Result<Step<Spawn, Waiting>, Halt> {
        let Some(Taken { way, periodic, synchronous }) = flagged(flags.0) else { return Ok(Step::Done(Answer::new(0))) };
        let Some(span) = span(delay.0) else { return Ok(Step::Done(Answer::new(0))) };
        let due = due_after(state.now, span).ok_or(Halt::Broken(sake_core::end::Broken::State("時計の期限")))?;
        let period = periodic.then_some(span);
        state.add(Event { due, period, notify: way.of(callback.0), user: user.0, synchronous })
    }

    fn resume(state: Setting<'_>, Waiting { event }: Waiting, service: Service) -> Result<Step<Spawn, Waiting>, Halt> {
        state.timers.started(service);
        state.add(event)
    }
}

/// timeKillEvent の借りる状態。
pub struct Killing<'a> {
    /// 時計。
    pub timers: &'a mut Timers,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// `timeKillEvent(番号)`。
///
/// # 契約
/// - 後: 時計を消せば TIMERR_NOERROR、無ければ TIMERR_NOCANDO。TIME_KILL_SYNCHRONOUS の時計の手続きを別のスレッドが呼んでいれば、戻るまで待つ @test(sake::guests mmtimer::the_default_host_matches_windows) @test(sake::guests mmevent::the_default_host_matches_windows)
pub struct TimeKillEvent;

impl Operation for TimeKillEvent {
    type Args = (TimerNumber,);
    type State<'a> = Killing<'a>;
    type Ask = Wait;
    type Next = ();

    fn start(state: Killing<'_>, (id,): (TimerNumber,)) -> Result<Step<Wait, ()>, Halt> {
        Ok(match state.timers.kill(id.0, state.thread) {
            Killed::Now => Step::Done(Answer::new(TIMERR_NOERROR)),
            Killed::Missing => Step::Done(Answer::new(TIMERR_NOCANDO)),
            Killed::After(idle) => Step::Ask(Wait { signals: Waited::One(idle), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false }, ()),
        })
    }

    fn resume(_: Killing<'_>, (): (), woken: Woken) -> Result<Step<Wait, ()>, Halt> {
        match woken {
            Woken::Signaled(_) | Woken::All | Woken::TimedOut | Woken::Alerted => Ok(Step::Done(Answer::new(TIMERR_NOERROR))),
            Woken::Refused => Err(Halt::Exhausted(kome::Resource::Objects)),
        }
    }
}

#[cfg(test)]
mod tests;
