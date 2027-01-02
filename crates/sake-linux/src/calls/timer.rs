//! プロセスのタイマー (`alarm`・`setitimer`・`timer_create`) のシステムコール。

mod descriptor;
pub(crate) use descriptor::{moment, ringing};
mod number;

pub use self::number::TimerCall;

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::posix_timer::{Measured, Notify};
use sake_linux_core::timens;
use sake_linux_core::signal::Signal;
use sake_linux_core::time::{SECOND, span};
use sake_linux_core::timer::Setting;
use sake_cpu::alu::low32;

use crate::abi::Abi;
use crate::calls::time::{Shape, since_1970};
use crate::run::ringing;
use crate::calls::{Address, Service};
use crate::end::Case;
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::thread::ProcessState;

/// 実時間のタイマー (`ITIMER_REAL`)。
const REAL: u32 = 0;
/// CPU の時間で進むタイマー (`ITIMER_VIRTUAL`・`ITIMER_PROF`) の番号の上。
const PROF: u32 = 2;
/// 1 マイクロ秒のナノ秒。
const MICRO: u64 = 1_000;
/// `struct sigevent` の大きさ。下は知らせ方。
const EVENT: usize = 64;
const SIGEV_SIGNAL: u32 = 0;
const SIGEV_NONE: u32 = 1;
const SIGEV_THREAD: u32 = 2;
const SIGEV_THREAD_ID: u32 = 4;
/// `timer_settime` の、時刻で頼む旗 (TIMER_ABSTIME)。
const ABSOLUTE: u32 = 1;

/// ナノ秒を、秒と中のマイクロ秒にする。
const fn pair(nanos: u64) -> [u64; 2] {
    [nanos / SECOND, nanos % SECOND / MICRO]
}

/// タイマーの時計が時刻の名前空間のずれを持つなら、その時計。
const fn shifted(measured: Measured) -> Option<timens::Clock> {
    match measured {
        Measured::Steady => Some(timens::Clock::Monotonic),
        Measured::Boot => Some(timens::Clock::Boottime),
        Measured::Wall => None,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// タイマーのシステムコール `call`。
    ///
    /// # 契約
    /// - 拒む: それぞれの呼び出しと同じ
    /// - 後: それぞれの呼び出しと同じ @test(timers_ring_like_linux) @test(processes_behave_like_linux)
    pub(super) fn timers(&mut self, call: TimerCall, [first, second, third, fourth]: [u64; 4]) -> Result<u64, Failure> {
        let id = low32(first);
        match call {
            TimerCall::Alarm => Ok(self.alarm(id)),
            TimerCall::DescriptorCreate => self.create_descriptor_timer(id, low32(second)),
            TimerCall::DescriptorSet(shape) => self.arm_descriptor_timer(id.cast_signed(), low32(second), (third, fourth), shape),
            TimerCall::DescriptorGet(shape) => self.read_descriptor_timer(id.cast_signed(), second, shape),
            TimerCall::GetInterval => self.get_timer(id, second),
            TimerCall::SetInterval => self.set_timer(id, second, third),
            TimerCall::Create => self.create_timer(id, second, third),
            TimerCall::Set(shape) => self.arm_timer(id, low32(second), (third, fourth), shape),
            TimerCall::Get(shape) => {
                let setting = self.process.timer.posix.get(id, self.host.now().nanos()).ok_or(Errno::Invalid)?;
                self.put_spec(second, shape, setting)
            }
            TimerCall::Overrun => Ok(self.process.timer.posix.overrun(id).ok_or(Errno::Invalid)?.into()),
            TimerCall::Delete => {
                if !self.process.timer.posix.delete(id) {
                    return Err(Errno::Invalid.into());
                }
                self.forget_stale();
                Ok(0)
            }
        }
    }

    /// 消したか掛け直したタイマーの、配っていないシグナルを捨てる。
    fn forget_stale(&mut self) {
        let ProcessState { handlers, timer, .. } = &mut *self.process;
        self.signals.retain_timers(handlers, |stamp| timer.posix.current(stamp));
    }

    /// timer_create(2)。
    ///
    /// # 契約
    /// - 拒む: 読み書きできない番地なら EFAULT、無い時計かシグナルか知らせ方なら EINVAL、タイマーの作れない時計なら EOPNOTSUPP。CPU の時間の時計と、他のスレッドを指す知らせは扱わない使い方
    /// - 後: 止まったタイマーを作り、番号を `at` に書く @test(processes_behave_like_linux)
    fn create_timer(&mut self, clock: u32, event: u64, at: u64) -> Result<u64, Failure> {
        let event = self.given(event, EVENT)?;
        let measured = match clock {
            0 | 11 => Measured::Wall,
            1 => Measured::Steady,
            7 => Measured::Boot,
            // (調整の無い時計と粗い時計には、タイマーが無い)
            4..=6 => return Err(Errno::NotSupported.into()),
            2 | 3 | 0x8000_0000.. => return Err(Failure::Unsupported(Case::OtherClock)),
            _ => return Err(Errno::Invalid.into()),
        };
        let upcoming = self.process.timer.posix.upcoming();
        let notify = match event {
            None => Notify::Signal { signal: Signal::ALARM, value: upcoming.into(), thread: None },
            Some(bytes) => self.notification(&bytes)?,
        };
        let id = self.process.timer.posix.create(measured, notify);
        if let Err(refused) = self.give(at, &id.to_le_bytes()) {
            self.process.timer.posix.delete(id);
            return Err(refused);
        }
        Ok(0)
    }

    /// `struct sigevent` の知らせ方。
    fn notification(&self, bytes: &[u8]) -> Result<Notify, Failure> {
        let word = self.abi.word();
        let field = |at: usize| bytes.get(at..).and_then(|rest| rest.first_chunk()).map(|four| u32::from_le_bytes(*four)).ok_or(Errno::BadAddress);
        let value = self.abi.decode(bytes).into_iter().next().ok_or(Errno::BadAddress)?;
        let (number, how) = (field(word)?, field(word.saturating_add(4))?);
        let thread = match how {
            SIGEV_NONE => return Ok(Notify::Quiet),
            SIGEV_SIGNAL | SIGEV_THREAD => None,
            SIGEV_THREAD_ID => {
                let target = self.target(field(word.saturating_add(8))?);
                if target != self.number && target != self.process.number() {
                    return Err(Failure::Unsupported(Case::TimerThread));
                }
                Some(target)
            }
            _ => return Err(Errno::Invalid.into()),
        };
        let signal = Signal::numbered(number).ok_or(Errno::Invalid)?;
        Ok(Notify::Signal { signal, value, thread })
    }

    /// timer_settime(2)。
    ///
    /// # 契約
    /// - 拒む: 新しい値が無いか正しくないか、無いタイマーなら EINVAL、読み書きできない番地なら EFAULT
    /// - 後: タイマーは頼みの通りで、`old` には前の残り @test(processes_behave_like_linux)
    fn arm_timer(&mut self, id: u32, flags: u32, (new, old): (u64, u64), shape: Shape) -> Result<u64, Failure> {
        let Some(Setting { value, every }) = self.given_spec(new, shape)? else { return Err(Errno::Invalid.into()) };
        let measured = self.process.timer.posix.measured(id).ok_or(Errno::Invalid)?;
        let now = self.host.now().nanos();
        // (時刻で頼まれた鳴る時は、今からの長さにする。過ぎていれば、呼び出しから戻る前に鳴る)
        let absolute = flags & ABSOLUTE != 0 && value != 0;
        let value = if absolute { self.host_time(shifted(measured), value) } else { value };
        let (value, late) = match self.reading(measured, now).checked_sub(value) {
            Some(late) if absolute => (1, Some(late.saturating_add(1))),
            None if absolute => (value.saturating_sub(self.reading(measured, now)), None),
            Some(_) | None => (value, None),
        };
        let before = self.process.timer.posix.set(id, now, Setting { value, every }).ok_or(Errno::Invalid)?;
        if let Some(late) = late {
            self.process.timer.posix.overdue(id, late);
            ringing::ring(self.process, self.signals, false, (self.number, now)).map_err(|_| state("タイマーのシグナルを残せない"))?;
        }
        self.forget_stale();
        if old == 0 { Ok(0) } else { self.put_spec(old, shape, before) }
    }

    /// 時計 `measured` の今の読みのナノ秒。`now` は単調な時計の読み。
    fn reading(&mut self, measured: Measured, now: u64) -> u64 {
        match measured {
            Measured::Steady | Measured::Boot => now,
            Measured::Wall => since_1970(self.host.wall()).total_nanos(),
        }
    }

    /// `struct itimerspec` (間隔、次まで) を `at` から読む。番地が 0 なら `None`。
    fn given_spec(&mut self, at: u64, shape: Shape) -> Result<Option<Setting>, Failure> {
        let size = shape.size(self.abi);
        let Some(bytes) = self.given(at, size.saturating_add(size))? else { return Ok(None) };
        let (every, value) = bytes.split_at_checked(size).ok_or(Errno::BadAddress)?;
        let every = span(shape.pair(self.abi, every))?;
        let value = span(shape.pair(self.abi, value))?;
        Ok(Some(Setting { value, every }))
    }

    /// `struct itimerspec` (間隔、次まで) を `at` に書く。
    fn put_spec(&mut self, at: u64, shape: Shape, Setting { value, every }: Setting) -> Result<u64, Failure> {
        let words = [every / SECOND, every % SECOND, value / SECOND, value % SECOND];
        let bytes = match shape {
            Shape::Long => self.abi.encode(&words),
            Shape::Wide => Abi::Arm64.encode(&words),
        };
        self.give(at, &bytes)
    }

    /// タイマーの番号を確かめる。
    fn real(which: u32) -> Result<(), Failure> {
        match which {
            REAL => Ok(()),
            1..=PROF => Err(Failure::Unsupported(Case::CpuTimer)),
            _ => Err(Errno::Invalid.into()),
        }
    }

    /// `struct itimerval` (間隔、次まで) を `at` に書く。`at` が 0 なら書かない。
    fn put_timer(&mut self, at: u64, Setting { value, every }: Setting) -> Result<(), Failure> {
        if at == 0 {
            return Ok(());
        }
        let [every_seconds, every_micros] = pair(every);
        let [seconds, micros] = pair(value);
        let bytes = self.abi.encode(&[every_seconds, every_micros, seconds, micros]);
        if !self.abi.reaches(at, u64::try_from(bytes.len()).map_err(|_| Errno::BadAddress)?) || self.memory.copy_out(at, &bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(())
    }

    /// 秒とマイクロ秒の組を、ナノ秒にする。
    fn timeval(&self, bytes: &[u8]) -> Result<u64, Failure> {
        let (seconds, micros) = Shape::Long.pair(self.abi, bytes);
        if micros >= SECOND / MICRO {
            return Err(Errno::Invalid.into());
        }
        Ok(span((seconds, micros.saturating_mul(MICRO)))?)
    }

    /// getitimer(2)。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら EINVAL、書けない番地なら EFAULT。CPU の時間で進むタイマーは扱わない使い方
    /// - 後: 次に鳴るまでと間隔 @test(timers_ring_like_linux)
    pub(super) fn get_timer(&mut self, which: u32, at: u64) -> Result<u64, Failure> {
        Self::real(which)?;
        if at == 0 {
            return Err(Errno::BadAddress.into());
        }
        let setting = self.process.timer.interval.get(self.host.now().nanos());
        self.put_timer(at, setting)?;
        Ok(0)
    }

    /// setitimer(2)。新しい値の番地が 0 なら止める。
    ///
    /// # 契約
    /// - 拒む: 無い番号か正しくない時間なら EINVAL、読み書きできない番地なら EFAULT。CPU の時間で進むタイマーは扱わない使い方
    /// - 後: タイマーは頼みの通りで、`old` には前の残り @test(timers_ring_like_linux)
    pub(super) fn set_timer(&mut self, which: u32, new: Address, old: u64) -> Result<u64, Failure> {
        let size = Shape::Long.size(self.abi);
        let setting = match self.given(new, size.saturating_add(size))? {
            None => Setting::default(),
            Some(bytes) => {
                let (every, value) = bytes.split_at_checked(size).ok_or(Errno::BadAddress)?;
                Setting { every: self.timeval(every)?, value: self.timeval(value)? }
            }
        };
        Self::real(which)?;
        let before = self.process.timer.interval.set(self.host.now().nanos(), setting);
        self.put_timer(old, before)?;
        Ok(0)
    }

    /// alarm(2)。
    ///
    /// # 契約
    /// - 後: `seconds` 秒の後に SIGALRM が届く。0 なら止める。戻り値は前の残りの秒 @test(timers_ring_like_linux)
    pub(super) fn alarm(&mut self, seconds: u32) -> u64 {
        let now = self.host.now().nanos();
        self.process.timer.interval.alarm(now, seconds)
    }
}
