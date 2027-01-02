//! io_uring_setup(2)・io_uring_enter(2)・io_uring_register(2)。輪の並びと進め方は [`sake_linux_core::uring`]、記述子は
//! [`sake_files`] が持ち、ここは番号と引数を読んで、要求を行う。

mod buffers;
mod abandoning;
mod chain;
mod direct;
mod draining;
mod expect;
mod guarding;
mod enter;
mod perform;
mod pbuf;
mod polling;
mod sensing;
mod running;
mod selecting;
mod mapping;
mod naming;
mod register;
mod registered;
mod state;
mod timing;

pub(crate) use self::state::Rings;
pub(crate) use self::sensing::settle;
pub(in crate::calls) use self::sensing::ring_readiness;
pub(crate) use self::timing::instants;

use sake_linux_core::uring::Draining;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use std::collections::VecDeque;
use sake_linux_core::uring::{Groups, Pool, self, PARAMETERS, Part, Rejected, Ring, Polls, Timers, flags};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_process::space::Object;

use self::state::{Instance, Window};
use super::{Failure, Service};
use crate::calls::files::failure;
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;

/// io_uring のシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingCall {
    /// `io_uring_setup`。
    Setup,
    /// `io_uring_enter`。
    Enter,
    /// `io_uring_register`。
    Register,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// io_uring の呼び出し `call` を行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、kome の失敗なら `End`
    /// - 後: 呼び出しの答え @test(uring::rings_behave_like_linux)
    pub(in crate::calls) fn ring(&mut self, call: RingCall, arguments: [u64; 6]) -> Result<u64, Failure> {
        let [first, second, third, ..] = arguments;
        match call {
            RingCall::Setup => self.ring_setup(low32(first), second),
            RingCall::Enter => self.ring_enter(arguments),
            RingCall::Register => self.ring_register(low32(first).cast_signed(), low32(second), third, low32(arguments[3])),
        }
    }

    /// io_uring_setup(2)。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EFAULT・EINVAL・ENXIO・EMFILE。IOPOLL・SQPOLL・`R_DISABLED`・`NO_MMAP` は扱わない使い方
    /// - 後: 輪の記述子と、`params` に決まった大きさと欄の場所 @test(uring::rings_behave_like_linux)
    fn ring_setup(&mut self, entries: u32, params: u64) -> Result<u64, Failure> {
        let mut bytes = <[u8; PARAMETERS]>::try_from(self.read_all(params, PARAMETERS)?).map_err(|_| state("輪の引数の長さ"))?;
        let asked = uring::asked(entries, &bytes).ok_or(state("輪の引数の欄"))?;
        let setup = uring::negotiate(asked).map_err(|rejected| match rejected {
            Rejected::Errno(errno) => Failure::Errno(errno),
            Rejected::Unheld => Failure::Unsupported(Case::RingSetup),
        })?;
        if setup.flags & flags::ATTACH_WQ != 0 {
            // (作業の組は、同じ OS の中で分け合うもので、ゲストから見える違いは無い)
            match self.disk.files.ring_of(asked.queue.cast_signed()) {
                Ok(_) => {}
                Err(sake_files::Failure::Refused(sake_files::Refusal::BadDescriptor)) => return Err(Errno::NothingThere.into()),
                Err(sake_files::Failure::Refused(sake_files::Refusal::NotSupported)) => return Err(Errno::Invalid.into()),
                Err(other) => return Err(failure(other)),
            }
        }
        setup.write_into(&mut bytes);
        self.write_all(params, &bytes)?;
        let (fd, number) = self.disk.files.ring_open().map_err(failure)?;
        for part in [Part::Rings, Part::Entries] {
            self.memory.space.open_sparse(Object::Queue { number, part: part.index() }, setup.layout.pages(part));
        }
        let unlimited = self.identity().superuser();
        let ring = Ring::new(setup.layout);
        ring.prepare(&mut Window { space: &mut self.memory.space, number })?;
        self.rings.insert(number, Instance { ring, flags: setup.flags, submitter: self.number, timers: Timers::default(), polls: Polls::default(), watch_number: 0, unchecked: BTreeSet::new(), stirred: 0, waiters: BTreeMap::new(), eventfd: None, files: None, buffers: None, retired: Vec::new(), unlimited, groups: Groups::default(), mapped: BTreeMap::new(), pool: Pool::default(), chains: BTreeMap::new(), ready: VecDeque::new(), chain_number: 0, woken: Vec::new(), draining: Draining::default(), held: VecDeque::new() });
        Ok(u64::from(fd.cast_unsigned()))
    }

    /// 記述子 `fd` の輪の番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、輪でなければ EOPNOTSUPP
    /// - 後: 輪の番号 @test(uring::rings_behave_like_linux)
    fn ring_number(&self, fd: i32) -> Result<u64, Failure> {
        self.disk.files.ring_of(fd).map_err(failure)
    }
}
