//! epoll_create(2)・epoll_ctl(2)・epoll_wait(2)。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_num::{Absent, OrAbsent as _};
use sake_files::store::Store;
use sake_files::{Happening, Interest, Watch, Watchable};
use sake_guestmem::region::Region;
use sake_linux_core::epoll::{self, Change, Event};

use super::poll::{Wait, happened, milliseconds};
use super::{Failure, Service};
use crate::calls::files::failure;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Waits;

/// `EPOLL_CLOEXEC`。
const CLOSE_ON_EXEC: u32 = 0x8_0000;
/// `EPOLLEXCLUSIVE`。
const EXCLUSIVE: u32 = 1 << 28;

/// `epoll_ctl` の引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Controlled {
    /// epoll と、見張る記述子。
    pub(super) watch: Watch,
    /// 操作。
    pub(super) operation: u32,
    /// `struct epoll_event` の番地。
    pub(super) event: u64,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// epoll_create(2)。
    ///
    /// # 契約
    /// - 拒む: 数が正でなければ EINVAL、空きが無ければ EMFILE
    /// - 後: 新しい epoll の記述子 @test(processes_behave_like_linux)
    pub(super) fn epoll_create(&mut self, count: i32) -> Result<u64, Failure> {
        if count <= 0 {
            return Err(Errno::Invalid.into());
        }
        self.epoll_open(0)
    }

    /// epoll_create1(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗は EINVAL、空きが無ければ EMFILE
    /// - 後: 新しい epoll の記述子 @test(processes_behave_like_linux)
    pub(super) fn epoll_open(&mut self, flags: u32) -> Result<u64, Failure> {
        if flags & !CLOSE_ON_EXEC != 0 {
            return Err(Errno::Invalid.into());
        }
        let fd = self.disk.files.epoll_open(flags != 0).map_err(failure)?;
        Ok(u64::from(fd.cast_unsigned()))
    }

    /// epoll_ctl(2)。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EFAULT・EBADF・EPERM・EINVAL・EEXIST・ENOENT。`AF_INET` のソケットや端末などの見張りは扱わない使い方
    /// - 後: 登録を足すか、替えるか、解く @test(processes_behave_like_linux)
    pub(super) fn epoll_control(&mut self, Controlled { watch, operation, event }: Controlled) -> Result<u64, Failure> {
        let change = epoll::change(operation);
        let word = self.abi.longs();
        let asked = if change == Some(Change::Delete) {
            None
        } else {
            let bytes = self.given(event, epoll::size(word))?.ok_or(Errno::BadAddress)?;
            Some(epoll::read(&bytes, word)?)
        };
        let Watch { epoll, fd } = watch;
        let itself = self.disk.files.is_epoll(epoll).map_err(failure)?;
        let watchable = self.disk.files.watchable(fd).map_err(failure)?;
        if watchable == Watchable::Never {
            return Err(Errno::NotPermitted.into());
        }
        if !itself || epoll == fd {
            return Err(Errno::Invalid.into());
        }
        let exclusive = asked.is_some_and(|event| event.events & EXCLUSIVE != 0);
        if exclusive && change == Some(Change::Modify) {
            return Err(Errno::Invalid.into());
        }
        if watchable == Watchable::Unheld || exclusive {
            return Err(Failure::Unsupported(Case::Watching));
        }
        let Some(change) = change else { return Err(Errno::Invalid.into()) };
        match (change, self.disk.files.epoll_holds(watch).map_err(failure)?) {
            (Change::Add, true) => return Err(Errno::Exists.into()),
            (Change::Delete | Change::Modify, false) => return Err(Errno::NoEntry.into()),
            (Change::Delete, true) => self.disk.files.epoll_delete(watch).map_err(failure)?,
            (Change::Add, false) | (Change::Modify, true) => {
                let Event { events, data } = asked.ok_or(Errno::BadAddress)?;
                self.disk.files.epoll_set(watch, Interest { events, data }, bits).map_err(failure)?;
            }
        }
        Ok(0)
    }

    /// epoll_wait(2)・epoll_pwait(2)。`mask` は待つ間に止めるシグナルの番地 (0 なら替えない)。
    ///
    /// # 契約
    /// - 拒む: `maxevents` が正でなければ EINVAL、開いていなければ EBADF、epoll でなければ EINVAL、書けなければ EFAULT
    /// - 後: 起きた物を書いて、その数。何も無ければ時間まで待って 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.host, self.memory, self.signals — 待った後で断る
    pub(super) fn epoll_wait(&mut self, epoll: i32, [at, mask, len]: [u64; 3], maxevents: u64, timeout: u32) -> Result<u64, Failure> {
        let mask = self.waiting_mask(mask, len)?;
        let word = self.abi.longs();
        let most = epoll::most(low32(maxevents), word)?;
        if !self.disk.files.is_epoll(epoll).map_err(failure)? {
            return Err(Errno::Invalid.into());
        }
        let wait = self.patience(milliseconds(timeout));
        self.under_mask(mask, |service| service.collect(epoll, at, most, wait))
    }

    /// 起きた物を `at` へ書く。無ければ `wait` の通りに待つ。
    fn collect(&mut self, epoll: i32, at: u64, most: usize, wait: Wait) -> Result<u64, Failure> {
        let size = epoll::size(self.abi.longs());
        if self.disk.files.epoll_pending(epoll, bits).map_err(failure)? {
            // (書ける所の分だけ取り出す。書けない所の分は列に残る)
            let mut room = vec![0; size.saturating_mul(most.min(usize::try_from(crate::disk::DESCRIPTORS).map_err(|_| Errno::Invalid)?))];
            let read = self.memory.copy_in(at, &mut room)?;
            let writable = self.memory.copy_out(at, room.get(..read).ok_or(Errno::BadAddress)?)?;
            let fits = writable.checked_div(size).absent(Absent::NotFound, 0);
            if fits == 0 {
                return Err(Errno::BadAddress.into());
            }
            let told = self.disk.files.epoll_harvest(epoll, fits, bits).map_err(failure)?;
            let bytes: Vec<u8> = told.iter().flat_map(|interest| epoll::write(Event { events: interest.events, data: interest.data }, self.abi.longs())).collect();
            if self.memory.copy_out(at, &bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
            return u64::try_from(told.len()).map_err(|_| Errno::Invalid.into());
        }
        let until = match wait {
            Wait::Not => return Ok(0),
            Wait::Until(until) => Some(until),
            Wait::Forever => None,
        };
        let waits = Waits { case: Case::EndlessPoll, done: 0, until, input: false, opened: None };
        match until {
            Some(until) if self.host.now() >= until => Ok(0),
            Some(until) if !self.others => {
                self.host.sleep_until(until);
                Ok(0)
            }
            Some(_) | None => Err(Failure::Waits(waits)),
        }
    }
}

/// 起きていることの旗。パイプと数える口の `poll` の答えと同じ。
const fn bits(happening: Happening) -> u32 {
    happened(happening.ready, happening.counter)
}
