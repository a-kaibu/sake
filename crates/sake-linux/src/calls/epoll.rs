//! epoll_create(2)・epoll_ctl(2)・epoll_wait(2)。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_num::{Absent, OrAbsent as _};
use sake_files::store::Store;
use sake_ordered::BTreeMap;
use crate::calls::uring::ring_readiness;
use sake_files::{Happening, Interest, Stirred, Watch, Watchable};
use sake_guestmem::region::Region;
use sake_linux_core::epoll::{self, Change, Event, Standing};

use super::poll::{Wait, happened, milliseconds};
use super::{Failure, Service};
use crate::disk::Disk;
use crate::calls::files::failure;
use crate::disk::{INPUT, Port};
use crate::end::{Case, End};
use crate::errno::Errno;
use crate::input::{Arrival, Input, Span};
use crate::mman::Waits;

/// `EPOLL_CLOEXEC`。
const CLOSE_ON_EXEC: u32 = 0x8_0000;
/// `EPOLLOUT | EPOLLWRNORM`。
const WRITABLE: u32 = 0x104;
/// 待たない。
const NOW: Span = Span::from_nanos(0);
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
    /// - 拒む: [`Self::epoll_asked`] と [`Self::epoll_apply`] の通り
    /// - 後: 登録を足すか、替えるか、解く @test(processes_behave_like_linux)
    pub(super) fn epoll_control(&mut self, Controlled { watch, operation, event }: Controlled) -> Result<u64, Failure> {
        let asked = self.epoll_asked(operation, event)?;
        self.epoll_apply(watch, operation, asked)
    }

    /// `epoll_ctl` の操作 `operation` の事象。消す操作は読まない。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT
    /// - 後: 番地 `event` の事象 @test(processes_behave_like_linux)
    pub(super) fn epoll_asked(&mut self, operation: u32, event: u64) -> Result<Option<Event>, Failure> {
        if epoll::change(operation) == Some(Change::Delete) {
            return Ok(None);
        }
        let shape = self.abi.events();
        let bytes = self.given(event, epoll::size(shape))?.ok_or(Errno::BadAddress)?;
        Ok(Some(epoll::read(&bytes, shape)?))
    }

    /// 読んだ事象 `asked` で登録を変える。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EBADF・EPERM・EINVAL・EEXIST・ENOENT。netlink のソケットや端末などの見張りは扱わない使い方
    /// - 後: 登録を足すか、替えるか、解く @test(processes_behave_like_linux) @test(uring::rings_control_epoll_like_linux)
    pub(super) fn epoll_apply(&mut self, watch: Watch, operation: u32, asked: Option<Event>) -> Result<u64, Failure> {
        let change = epoll::change(operation);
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
                self.register(watch, Interest { events, data })?;
            }
        }
        Ok(0)
    }

    /// `watch` の見張りを足すか替える。
    fn register(&mut self, watch: Watch, interest: Interest) -> Result<(), Failure> {
        if self.disk.port(watch.fd.cast_unsigned()).map_err(failure)? == Some(Port::Input) {
            hear(self.disk, self.input)?;
        }
        let (input, rings) = (self.disk.fed.bits(), self.ring_states()?);
        self.disk.files.epoll_set(watch, interest, |happening| bits(happening, input, &rings)).map_err(failure)
    }

    /// epoll_wait(2)・epoll_pwait(2)。`mask` は待つ間に止めるシグナルの番地 (0 なら替えない)。
    ///
    /// # 契約
    /// - 拒む: `maxevents` が正でなければ EINVAL、開いていなければ EBADF、epoll でなければ EINVAL、書けなければ EFAULT
    /// - 後: 起きた物を書いて、その数。何も無ければ時間まで待って 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.host, self.memory, self.signals — 待った後で断る
    pub(super) fn epoll_wait(&mut self, epoll: i32, [at, mask, len]: [u64; 3], maxevents: u64, timeout: u32) -> Result<u64, Failure> {
        let mask = self.waiting_mask(mask, len)?;
        let shape = self.abi.events();
        let most = epoll::most(low32(maxevents), shape)?;
        if !self.disk.files.is_epoll(epoll).map_err(failure)? {
            return Err(Errno::Invalid.into());
        }
        let wait = self.patience(milliseconds(timeout));
        self.under_mask(mask, |service| service.collect(epoll, at, most, wait))
    }

    /// epoll `epoll` が標準入力を見張るなら、その様子を聞く。見張っているかを返す。
    pub(super) fn hear_for(&mut self, epoll: i32) -> Result<bool, Failure> {
        let watches = self.disk.files.epoll_asks(epoll, INPUT).map_err(failure)?.is_some();
        if watches {
            hear(self.disk, self.input)?;
        }
        Ok(watches)
    }

    /// epoll `epoll` に、取り出せる物があるか。標準入力の様子は、最後に聞いたもの。
    pub(super) fn epoll_readable(&mut self, epoll: i32) -> Result<bool, Failure> {
        let rings = self.ring_states()?;
        self.epoll_has(epoll, rings)
    }

    /// 輪の様子を `rings` として、取り出せる物があるか。
    fn epoll_has(&mut self, epoll: i32, rings: BTreeMap<u64, u32>) -> Result<bool, Failure> {
        let input = self.disk.fed.bits();
        self.disk.files.epoll_pending(epoll, |happening| bits(happening, input, &rings)).map_err(failure)
    }

    /// 開いている輪ごとの、今起きていること。
    fn ring_states(&mut self) -> Result<BTreeMap<u64, u32>, Failure> {
        let mut states = BTreeMap::new();
        for number in self.disk.files.rings() {
            let ready = ring_readiness(self.rings, &mut self.memory.space, number).map_err(Failure::End)?;
            states.insert(number, happened(ready, false));
        }
        Ok(states)
    }

    /// 起きた物を `at` へ書く。無ければ `wait` の通りに待つ。
    fn collect(&mut self, epoll: i32, at: u64, most: usize, wait: Wait) -> Result<u64, Failure> {
        let watches = self.hear_for(epoll)?;
        // (待っている間に、このスレッドの要求の task_work が来れば、輪の答えが置かれる前に起き、ほかに何も無ければ EINTR)
        let notified = self.rings.take_notified(self.number);
        if notified && self.resumed.is_some() && !self.epoll_has(epoll, BTreeMap::new())? {
            return Err(Errno::Interrupted.into());
        }
        if self.epoll_readable(epoll)? {
            return self.deliver(epoll, at, most);
        }
        let until = match wait {
            Wait::Not => return Ok(0),
            Wait::Until(until) => Some(until),
            Wait::Forever => None,
        };
        // (まだ何も届いていない標準入力は、ホストで待てる)
        let listens = watches && self.disk.fed.bits() == 0;
        if listens && !self.others {
            let limit = until.map(|until| Span::from_nanos(until.nanos().saturating_sub(self.host.now().nanos())));
            self.input.wait(limit).map_err(|error| Failure::End(End::Host(error)))?;
            hear(self.disk, self.input)?;
            if self.epoll_readable(epoll)? {
                return self.deliver(epoll, at, most);
            }
        }
        let waits = Waits { case: Case::EndlessPoll, done: 0, until, input: listens, opened: None, queued: 0, reading: None };
        match until {
            Some(until) if self.host.now() >= until => Ok(0),
            Some(until) if !self.others => {
                self.host.sleep_until(until);
                Ok(0)
            }
            Some(_) | None => Err(Failure::Waits(waits)),
        }
    }

    /// 起きた物を `at` へ書いて、その数を返す。
    fn deliver(&mut self, epoll: i32, at: u64, most: usize) -> Result<u64, Failure> {
        let size = epoll::size(self.abi.events());
        // (書ける所の分だけ取り出す。書けない所の分は列に残る)
        let mut room = vec![0; size.saturating_mul(most.min(usize::try_from(crate::disk::DESCRIPTORS).map_err(|_| Errno::Invalid)?))];
        let read = self.memory.copy_in(at, &mut room)?;
        let writable = self.memory.copy_out(at, room.get(..read).ok_or(Errno::BadAddress)?)?;
        let fits = writable.checked_div(size).absent(Absent::NotFound, 0);
        if fits == 0 {
            return Err(Errno::BadAddress.into());
        }
        let (input, rings) = (self.disk.fed.bits(), self.ring_states()?);
        let told = self.disk.files.epoll_harvest(epoll, fits, |happening| bits(happening, input, &rings)).map_err(failure)?;
        let bytes: Vec<u8> = told.iter().flat_map(|interest| epoll::write(Event { events: interest.events, data: interest.data }, self.abi.events())).collect();
        if self.memory.copy_out(at, &bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        u64::try_from(told.len()).map_err(|_| Errno::Invalid.into())
    }
}

/// 起きていることの旗。パイプと数える口の `poll` の答えと同じ。`input` は標準入力の旗で、標準の出力はいつも書ける。
/// `rings` は輪ごとの旗。
fn bits(happening: Happening, input: u32, rings: &BTreeMap<u64, u32>) -> u32 {
    match happening {
        Happening::Ring(number) => rings.get(&number).copied().absent(Absent::NotFound, 0),
        Happening::Held { ready, counter } => happened(ready, counter),
        Happening::Outside(INPUT) => input,
        Happening::Outside(_) => WRITABLE,
    }
}

/// 標準入力の今の様子を聞いて、新しく起きていれば、見張る epoll と輪を起こす。
pub(crate) fn hear<I: Input, S: Store>(disk: &mut Disk<S>, input: &mut I) -> Result<(), End> {
    let standing = match input.wait(Some(NOW)).map_err(End::Host)? {
        Arrival::Nothing => Standing::Nothing,
        Arrival::Ended => Standing::Ended,
        Arrival::Bytes => Standing::Waiting(input.arrived().map_err(End::Host)?.len()),
    };
    let news = disk.fed.hear(standing);
    if news != 0 {
        disk.files.epoll_arrived(Stirred { outside: INPUT, bits: news });
    }
    Ok(())
}
