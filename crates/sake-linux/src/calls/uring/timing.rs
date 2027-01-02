//! 時間切れを待たせることと、終わったものの答えを置くこと。

use sake_core::host::{Clock, Console, Control, WallClock};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Repeat, Completion, Instants, Operation, Schedule, TimeoutRequest, Timebase, Timer, Timespec, Verdict, nanoseconds};
use sake_linux_core::timens;
use sake_process::abort::Abort;

use super::chain::Tag;
use super::perform::negative;
use super::state::{Instance, Window};
use crate::abi::Abi;
use crate::calls::time::since_1970;
use crate::calls::{Failure, Service};
use crate::end::End;
use crate::errno::Errno;
use crate::input::Input;

/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// 二つの時計の今の時刻。
pub(crate) fn instants(monotonic: u64, wall: WallClock) -> Instants {
    let moment = since_1970(wall);
    Instants { monotonic, real: moment.seconds.saturating_mul(SECOND).saturating_add(moment.nanos) }
}

impl Instance {
    /// 時間切れの終わりでない答えを置き、続けて数の満ちた時間切れの答えを置く。`later` は `first` の後で置く分。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: `first`、`later`、数の満ちた時間切れの順に置いた @test(uring::rings_time_out_like_linux)
    pub(super) fn publish<R: Region>(&mut self, window: &mut Window<'_, '_, R>, first: &[Completion], later: &[Completion]) -> Result<(), Abort> {
        let mut full = Vec::new();
        for batch in [first, later] {
            let mut posted = 0_u32;
            for &completion in batch {
                posted = posted.saturating_add(u32::from(self.post(window, completion)?));
            }
            full.extend(self.timers.counted(posted));
        }
        for completion in full {
            self.post(window, completion)?;
        }
        Ok(())
    }

    /// 時刻が来て `floor` 以上過ぎた時間切れの答えを置く。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 時刻の来た時間切れは待たない @test(uring::rings_time_out_like_linux)
    pub(super) fn expire_timers<R: Region>(&mut self, window: &mut Window<'_, '_, R>, now: Instants, floor: u64) -> Result<(), Abort> {
        let room = self.ring.room(window)?;
        for completion in self.timers.expire_overdue(now, room, floor) {
            self.post(window, completion)?;
        }
        Ok(())
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 呼んだスレッドの `enter` の待ちをやめる。答えが置いてあれば真。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 待ちは無い @test(uring::rings_time_out_like_linux)
    pub(in crate::calls) fn ring_leave(&mut self) -> Result<bool, End> {
        let Some(number) = self.rings.awaited_by(self.number) else { return Ok(false) };
        let Some(instance) = self.rings.get_mut(number) else { return Ok(false) };
        instance.waiters.remove(&self.number);
        Ok(instance.ring.ready(&mut Window { space: &mut self.memory.space, number })? > 0)
    }

    /// 今の二つの時計。
    pub(super) fn instants(&mut self) -> Instants {
        let monotonic = self.host.now().nanos();
        instants(monotonic, self.host.wall())
    }

    /// `address` の `struct __kernel_timespec` の秒とナノ秒。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT
    /// - 後: 32bit の呼び出しは、ナノ秒の上の 32 ビットを捨てる @test(uring::rings_time_out_like_linux)
    pub(super) fn ring_time(&mut self, address: u64) -> Result<Timespec, Failure> {
        let bytes = self.read_all(address, 16)?;
        let part = |at: usize| bytes.get(at..).and_then(|rest| rest.first_chunk::<8>()).map(|field| i64::from_le_bytes(*field)).ok_or(Errno::BadAddress);
        let nanos = part(8)?;
        let nanos = match self.abi {
            Abi::I386 => nanos & 0xFFFF_FFFF,
            Abi::Arm64 | Abi::X64 => nanos,
        };
        Ok(Timespec { seconds: part(0)?, nanos })
    }

    /// 呼んだスレッドの見る時計 `clock` の時刻で頼まれた時刻を、ホストの読みにする。長さはそのまま。
    pub(super) fn ring_host(&self, schedule: Schedule, clock: Timebase) -> Schedule {
        let Schedule::At(at) = schedule else { return schedule };
        let shifted = match clock {
            Timebase::Monotonic => Some(timens::Clock::Monotonic),
            Timebase::Boot => Some(timens::Clock::Boottime),
            Timebase::Real => None,
        };
        Schedule::At(self.host_time(shifted, at))
    }

    /// 時間切れの要求の時刻。
    fn ring_schedule(&mut self, address: u64, absolute: bool) -> Result<Schedule, Failure> {
        let time = nanoseconds(self.ring_time(address)?).ok_or(Errno::Invalid)?;
        Ok(if absolute { Schedule::At(time) } else { Schedule::After(time) })
    }

    /// 時間切れの要求の時刻と付け直しの時刻を、受け付けで読む。読めないか負なら受け付けの失敗。
    pub(super) fn ring_scheduled(&mut self, verdict: Verdict) -> Result<(Verdict, Option<Schedule>), Failure> {
        let Verdict::Perform { operation, user_data, .. } = verdict else { return Ok((verdict, None)) };
        let asked = match operation {
            Operation::Timeout(request) => (request.address, request.absolute),
            Operation::LinkTimeout(request) => (request.address, request.absolute),
            Operation::TimeoutRemove { update: Some(update), .. } => (update.address, update.absolute),
            Operation::Transfer { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::TimeoutRemove { update: None, .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => return Ok((verdict, None)),
        };
        match self.ring_schedule(asked.0, asked.1) {
            Ok(schedule) => Ok((verdict, Some(schedule))),
            Err(Failure::Errno(refused)) => Ok((Verdict::Refused(Completion { user_data, result: negative(refused), flags: 0, chain: None, hidden: false }), None)),
            Err(other) => Err(other),
        }
    }

    /// 輪 `number` に時間切れを待たせる。
    ///
    /// # 契約
    /// - 拒む: 時刻が読めなければ EFAULT、負なら EINVAL
    /// - 後: 時刻か数で終わるまで待つ @test(uring::rings_time_out_like_linux)
    pub(super) fn ring_timeout(&mut self, number: u64, request: TimeoutRequest, (tag, schedule): (Tag, Option<Schedule>)) -> Result<(), Failure> {
        let schedule = schedule.ok_or(crate::end::state("時間切れの時刻が無い"))?;
        let (absolute, deadline) = self.ring_host(schedule, request.clock).deadline(self.instants());
        let instance = self.rings.get_mut(number).ok_or(crate::end::state("輪が無い"))?;
        instance.timers.arm(Timer { user_data: tag.user_data, clock: request.clock, absolute, deadline, remaining: (request.count > 0 && !request.repeating).then_some(request.count), repeat: request.repeating.then_some(Repeat { schedule, left: (request.count > 0).then_some(request.count) }), expiry_succeeds: request.expiry_succeeds, quiet: tag.quiet, chain: tag.chain, thread: self.number });
        Ok(())
    }

    /// 輪 `number` の時間切れ `target` を、取り消すか付け直す。内側の答えは、取り消したものの答えか、要求の答えの誤り。
    ///
    /// # 契約
    /// - 拒む: 時刻が読めなければ EFAULT、負なら EINVAL (受け付けの失敗)。そのような時間切れが無ければ内側の ENOENT
    /// - 後: 取り消したものは待たない @test(uring::rings_time_out_like_linux)
    pub(super) fn ring_timeout_remove(&mut self, number: u64, target: u64, update: Option<(Schedule, bool)>) -> Result<Result<Option<Completion>, Errno>, Failure> {
        let now = self.instants();
        let instance = self.rings.get_mut(number).ok_or(crate::end::state("輪が無い"))?;
        match update {
            None => Ok(instance.timers.cancel(Some(target)).map(Some).ok_or(Errno::NoEntry)),
            Some((schedule, linked)) => {
                // (新しい時刻は、付け直される時間切れの時計のもの)
                let clock = if linked { instance.watch_clock(target) } else { instance.timers.clock(target) };
                let schedule = match clock {
                    Some(clock) => self.ring_host(schedule, clock),
                    None => schedule,
                };
                let instance = self.rings.get_mut(number).ok_or(crate::end::state("輪が無い"))?;
                let moved = if linked { instance.rearm_watch(target, schedule, now) } else { instance.timers.rearm(target, schedule, now) };
                Ok(if moved { Ok(None) } else { Err(Errno::NoEntry) })
            }
        }
    }
}
