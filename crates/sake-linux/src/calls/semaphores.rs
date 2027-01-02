//! System V のセマフォの呼び出し (`semget`・`semop`・`semtimedop`・`semctl`)。

use kome::Instant;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::ipc::Get;
use sake_linux_core::ipc::Want;
use sake_linux_core::ipc::msg::Way;
use sake_linux_core::ipc::sem::{self, Actor, Applied, Command, Member, Operating, Operation};
use sake_linux_core::time::span;
use sake_mem::guest::{host_len, len64};

use crate::abi::Abi;
use crate::calls::time::Shape;
use crate::calls::{Service, time::since_1970};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// セマフォの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemaphoreCall {
    /// semget。
    Get,
    /// semop (時間の限りが無い)。
    Operate,
    /// 秒とナノ秒が 64 ビットずつの semtimedop。
    OperateWide,
    /// semctl。
    Control,
}

/// 時間の限りの並び。
#[derive(Clone, Copy)]
pub(in crate::calls) enum Timing {
    /// `long` ずつ。
    Long,
    /// 64 ビットずつ。
    Wide,
}

/// `semctl` の引数。
#[derive(Clone, Copy)]
pub(in crate::calls) struct ControlSet {
    pub(in crate::calls) set: u32,
    pub(in crate::calls) number: u32,
    pub(in crate::calls) command: u32,
    pub(in crate::calls) argument: u64,
    pub(in crate::calls) way: Way,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// セマフォの呼び出し `call` を行う。
    ///
    /// # 契約
    /// - 拒む: [`sem::Queues`] の通りと、触れられない番地なら EFAULT、時間が過ぎれば EAGAIN
    /// - 後: 組の番号、値、数、他は 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory, self.ipc — 答えを書けない
    pub(in crate::calls) fn semaphores(&mut self, call: SemaphoreCall, [first, second, third, fourth, ..]: [u64; 6]) -> Result<u64, Failure> {
        match call {
            SemaphoreCall::Get => self.semaphore_set(low32(first), low32(second), low32(third)),
            SemaphoreCall::Operate => self.semaphore_operate(low32(first), second, low32(third), None),
            SemaphoreCall::OperateWide => self.semaphore_operate(low32(first), second, low32(third), Some((fourth, Timing::Wide))),
            SemaphoreCall::Control => {
                let way = match self.abi {
                    Abi::I386 => Way::Direct,
                    Abi::Arm64 => Way::Wide,
                    Abi::X64 => Way::Padded,
                };
                self.semaphore_control(ControlSet { set: low32(first), number: low32(second), command: low32(third), argument: fourth, way })
            }
        }
    }

    pub(in crate::calls) fn semaphore_set(&mut self, key: u32, count: u32, flags: u32) -> Result<u64, Failure> {
        let by = self.actor();
        Ok(self.ipc.of_mut(self.number).semaphores.open(Get { key, flags, most: sem::MOST_SETS }, count, by.caller, by.time)?.into())
    }

    fn actor(&mut self) -> Actor {
        let time = since_1970(self.host.wall()).seconds;
        Actor { thread: self.number, process: self.identity().process, caller: self.caller(), time }
    }

    pub(in crate::calls) fn semaphore_operate(&mut self, set: u32, at: u64, count: u32, timeout: Option<(u64, Timing)>) -> Result<u64, Failure> {
        // (待っていた呼び出しは、答えが来るか、時間が過ぎるまで)
        if let Some(waits) = self.resumed {
            if let Some(answer) = self.ipc.of_mut(self.number).semaphores.answered(self.number) {
                answer?;
                return Ok(0);
            }
            if waits.until.is_some_and(|until| self.host.now() >= until) {
                self.ipc.of_mut(self.number).semaphores.forget(self.number);
                return Err(Errno::Again.into());
            }
            return Err(Failure::Waits(waits));
        }
        let count = host_len(count);
        if count == 0 {
            return Err(Errno::Invalid.into());
        }
        if count > sem::MOST_OPERATIONS {
            return Err(Errno::ArgumentsTooLong.into());
        }
        if set.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let bytes = self.read_all(at, count.saturating_mul(6))?;
        let (records, _) = bytes.as_chunks::<6>();
        let operations: Vec<Operation> = records.iter().map(|record| Operation::read(record)).collect::<Result<_, _>>()?;
        let length = self.timeout(timeout)?;
        let until = match length {
            Some(length) => Some(self.until(length)?),
            None => None,
        };
        let by = self.actor();
        match self.ipc.of_mut(self.number).semaphores.operate(Operating { set, operations }, by)? {
            Applied::Done => Ok(0),
            Applied::Waits if length == Some(0) => {
                self.ipc.of_mut(self.number).semaphores.forget(self.number);
                Err(Errno::Again.into())
            }
            Applied::Waits => Err(Failure::Waits(Waits { case: Case::EndlessSemaphore, done: 0, until, input: false, opened: None, queued: 0, reading: None })),
        }
    }

    /// `at` の時間の限りのナノ秒。`at` が 0 なら無い。
    fn timeout(&mut self, timeout: Option<(u64, Timing)>) -> Result<Option<u64>, Failure> {
        let Some((at, timing)) = timeout else { return Ok(None) };
        let (abi, shape) = match timing {
            Timing::Long => (self.abi, Shape::Long),
            Timing::Wide => (self.abi, Shape::Wide),
        };
        let Some(bytes) = self.given(at, shape.size(abi))? else { return Ok(None) };
        Ok(Some(span(shape.pair(abi, &bytes))?))
    }

    /// 今から `length` ナノ秒の後の時刻。
    fn until(&mut self, length: u64) -> Result<Instant, Failure> {
        let now = self.host.now().nanos();
        Ok(self.deadline(Some(length.min(u64::MAX.saturating_sub(now)))).ok_or(crate::end::state("待ち終える時刻"))?)
    }

    pub(in crate::calls) fn semaphore_control(&mut self, ControlSet { set, number, command, argument, way }: ControlSet) -> Result<u64, Failure> {
        if set.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let command = Command::requested(command, way)?;
        let by = self.actor();
        match command {
            Command::Remove => self.ipc.of_mut(self.number).semaphores.remove(set, by.caller)?,
            Command::Set(layout) => {
                let record = self.read_all(argument, sem::size(layout))?;
                let view = self.view();
                self.ipc.of_mut(self.number).semaphores.configure(set, layout.ownership(&record)?, by.caller, view, by.time)?;
            }
            Command::Limits | Command::Usage => {
                let (highest, record) = self.ipc.of_mut(self.number).semaphores.limits(command == Command::Usage);
                self.write_all(argument, &record)?;
                return Ok(highest.into());
            }
            Command::Stat(_) | Command::ByPlace(_) | Command::AnyByPlace(_) => {
                let view = self.view();
                let (answer, record) = self.ipc.of_mut(self.number).semaphores.described(set, command, by.caller, view)?;
                self.write_all(argument, &record)?;
                return Ok(answer.into());
            }
            Command::Process | Command::Value | Command::Waiting | Command::WaitingZero => return Ok(self.ipc.of_mut(self.number).semaphores.one(Member { set, number }, command, by.caller, self.pids.view(self.number))?.into()),
            Command::Values => {
                let record = self.ipc.of_mut(self.number).semaphores.values(set, by.caller)?;
                self.write_all(argument, &record)?;
            }
            Command::Assign => self.ipc.of_mut(self.number).semaphores.assign(Member { set, number }, low32(argument).cast_signed(), by)?,
            Command::AssignAll => {
                let count = self.ipc.of_mut(self.number).semaphores.count(set, Want::Write, by.caller)?;
                let record = self.read_all(argument, usize::try_from(len64(count).saturating_mul(2)).map_err(|_| Errno::Invalid)?)?;
                self.ipc.of_mut(self.number).semaphores.assign_all(set, &record, by)?;
            }
        }
        Ok(0)
    }
}
