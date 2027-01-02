//! 記述子で読むタイマー (`timerfd_create`・`timerfd_settime`・`timerfd_gettime`)。

use kome::Instant;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Arming, Due, Files, Moment, Remaining, Timeline};
use sake_guestmem::region::Region;
use sake_linux_core::timens;
use sake_linux_core::timer::Setting;

use crate::calls::time::{Shape, since_1970};
use crate::calls::{Address, Service};
use crate::calls::files::{failure, shown, status};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

const CLOEXEC: u32 = 0x8_0000;
const NONBLOCK: u32 = 0x800;
/// `timerfd_settime` の旗。時刻で掛ける (TFD_TIMER_ABSTIME) と、時計を合わせ直したら知らせる (TFD_TIMER_CANCEL_ON_SET)。
const ABSOLUTE: u32 = 1;
const CANCEL_ON_SET: u32 = 2;

/// 二つの時計の今の読み。
pub(crate) fn moment<H: Clock + Console>(host: &mut H) -> Moment {
    let steady = host.now().nanos();
    Moment { steady, wall: since_1970(host.wall()).total_nanos() }
}

/// 掛かっている記述子のタイマーの、一番早い時刻。
pub(crate) fn ringing<H: Clock + Console, S: Store>(host: &mut H, files: &Files<S>) -> Option<Instant> {
    files.next_alarm(|| moment(host)).map(Instant::from_nanos)
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// timerfd_create(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か時計なら EINVAL、起こす時計に特権が無ければ EPERM、記述子が空いていなければ EMFILE
    /// - 後: 掛かっていないタイマーの記述子 @test(descriptor_timers_match_linux)
    pub(super) fn create_descriptor_timer(&mut self, clock: u32, flags: u32) -> Result<u64, Failure> {
        if flags & !(CLOEXEC | NONBLOCK) != 0 {
            return Err(Errno::Invalid.into());
        }
        // (CLOCK_REALTIME・MONOTONIC・BOOTTIME と、眠りから起こす REALTIME_ALARM・BOOTTIME_ALARM)
        let (timeline, wakes) = match clock {
            0 => (Timeline::Wall, false),
            1 => (Timeline::Steady, false),
            7 => (Timeline::Boot, false),
            8 => (Timeline::Wall, true),
            9 => (Timeline::Boot, true),
            _ => return Err(Errno::Invalid.into()),
        };
        if wakes && !self.process.identity(self.thread).superuser() {
            return Err(Errno::NotPermitted.into());
        }
        let fd = self.disk.files.alarm(timeline, status(flags & NONBLOCK), flags & CLOEXEC != 0).map_err(failure)?;
        Ok(shown(fd))
    }

    /// timerfd_settime(2)。
    ///
    /// # 契約
    /// - 拒む: 新しい値を読めなければ EFAULT、知らない旗か正しくない時間かタイマーでない記述子なら EINVAL、開いていなければ EBADF
    /// - 後: タイマーは頼みの通りで、`old` には前の残り @test(descriptor_timers_match_linux)
    /// - 失敗: 変えうる self.disk — `old` を書けない番地なら、掛け直した後で EFAULT
    pub(super) fn arm_descriptor_timer(&mut self, fd: i32, flags: u32, (new, old): (Address, Address), shape: Shape) -> Result<u64, Failure> {
        let Some(Setting { value, every }) = self.given_spec(new, shape)? else { return Err(Errno::BadAddress.into()) };
        if flags & !(ABSOLUTE | CANCEL_ON_SET) != 0 {
            return Err(Errno::Invalid.into());
        }
        let due = match value {
            0 => Due::Never,
            at if flags & ABSOLUTE != 0 => {
                let clock = match self.disk.files.alarm_timeline(fd).map_err(failure)? {
                    Timeline::Steady => Some(timens::Clock::Monotonic),
                    Timeline::Boot => Some(timens::Clock::Boottime),
                    Timeline::Wall => None,
                };
                Due::At(self.host_time(clock, at))
            }
            length => Due::After(length),
        };
        let now = moment(self.host);
        let before = self.disk.files.arm(fd, now, Arming { due, every }).map_err(failure)?;
        // (過ぎた時刻で掛ければ、戻る前に読める)
        self.disk.files.pass_alarms(|| now);
        if old == 0 { Ok(0) } else { self.put_remaining(old, shape, before) }
    }

    /// timerfd_gettime(2)。
    ///
    /// # 契約
    /// - 拒む: タイマーでない記述子なら EINVAL、開いていなければ EBADF、書けない番地なら EFAULT
    /// - 後: 次の時刻までの残りと間隔 @test(descriptor_timers_match_linux)
    pub(super) fn read_descriptor_timer(&mut self, fd: i32, at: Address, shape: Shape) -> Result<u64, Failure> {
        let now = moment(self.host);
        let remaining = self.disk.files.remaining(fd, now).map_err(failure)?;
        self.put_remaining(at, shape, remaining)
    }

    fn put_remaining(&mut self, at: Address, shape: Shape, Remaining { value, every }: Remaining) -> Result<u64, Failure> {
        self.put_spec(at, shape, Setting { value, every })
    }
}
