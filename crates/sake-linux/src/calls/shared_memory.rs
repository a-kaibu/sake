//! System V の共有メモリの呼び出し (`shmget`・`shmat`・`shmdt`・`shmctl`) と、対応づけの変化の数え方。

use sake_process::space::Object;
use sake_linux_core::limits::LOCKED_MEMORY;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::ipc::shm::{self, Backing, Command, Locking, Opening, Visit};
use sake_linux_core::ipc::{Get, Layout};

use crate::abi::Abi;
use crate::calls::{Service, time::since_1970};
use crate::end::End;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, MACHINE_MEMORY, Placement, SharedSegment};

/// 共有メモリの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentCall {
    /// shmget。
    Get,
    /// shmat。
    Attach,
    /// shmdt。
    Detach,
    /// shmctl。
    Control,
}

/// `shmctl` の引数。
#[derive(Clone, Copy)]
pub(in crate::calls) struct ControlSegment {
    pub(in crate::calls) segment: u32,
    pub(in crate::calls) command: u32,
    pub(in crate::calls) at: u64,
    pub(in crate::calls) layout: Layout,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 共有メモリの呼び出し `call` を行う。
    ///
    /// # 契約
    /// - 拒む: [`shm::Segments`] と対応づけの通りと、触れられない番地なら EFAULT
    /// - 後: 組の番号、対応づけた番地、他は 0 か使っている一番後ろの場所 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory, self.ipc — 答えを書けない
    pub(in crate::calls) fn segments(&mut self, call: SegmentCall, [first, second, third, ..]: [u64; 6]) -> Result<u64, Failure> {
        match call {
            SegmentCall::Get => self.segment_open(low32(first), second, low32(third)),
            SegmentCall::Attach => self.segment_attach(low32(first), second, low32(third)),
            SegmentCall::Detach => self.segment_detach(first),
            SegmentCall::Control => {
                let layout = match self.abi {
                    Abi::I386 => Layout::Narrow,
                    Abi::Arm64 | Abi::X64 => Layout::Wide,
                };
                self.segment_control(ControlSegment { segment: low32(first), command: low32(second), at: third, layout })
            }
        }
    }

    fn visit(&mut self) -> Visit {
        let time = since_1970(self.host.wall()).seconds;
        Visit { process: self.identity().process, time }
    }

    pub(in crate::calls) fn segment_open(&mut self, key: u32, size: u64, flags: u32) -> Result<u64, Failure> {
        let by = self.visit();
        let opening = Opening { get: Get { key, flags, most: shm::MOST_SEGMENTS }, size, memory: MACHINE_MEMORY, backing: self.ipc.next_backing() };
        let caller = self.caller();
        let segments = &mut self.ipc.of_mut(self.number).segments;
        let id = segments.open(opening, caller, by)?;
        let (span, backing) = (segments.span(id)?, segments.backing(id)?);
        self.memory.space.open_sparse(Object::Segment(backing.0), span);
        Ok(id.into())
    }

    pub(in crate::calls) fn segment_attach(&mut self, segment: u32, at: u64, flags: u32) -> Result<u64, Failure> {
        if segment.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let placement = Placement::requested(at, flags)?;
        let caller = self.caller();
        let found = self.ipc.of(self.number).segments.attaching(segment, placement.access(), caller)?;
        self.memory.attach(SharedSegment { id: segment, key: found.key, backing: found.backing, span: found.span }, placement)
    }

    pub(in crate::calls) fn segment_detach(&mut self, at: u64) -> Result<u64, Failure> {
        self.memory.detach(at)?;
        Ok(0)
    }

    pub(in crate::calls) fn segment_control(&mut self, ControlSegment { segment, command, at, layout }: ControlSegment) -> Result<u64, Failure> {
        if segment.cast_signed() < 0 || command.cast_signed() < 0 {
            return Err(Errno::Invalid.into());
        }
        let by = self.visit();
        let caller = self.caller();
        let command = Command::requested(command)?;
        match command {
            Command::Remove => {
                if let Some(backing) = self.ipc.of_mut(self.number).segments.remove(segment, caller)? {
                    self.close_segment(backing)?;
                }
                Ok(0)
            }
            Command::Set => {
                let record = self.read_all(at, shm::size(layout))?;
                let view = self.view();
                self.ipc.of_mut(self.number).segments.configure(segment, layout.ownership(&record)?, caller, view, by.time)?;
                Ok(0)
            }
            Command::Lock | Command::Unlock => {
                let lockable = self.process.limits.get(LOCKED_MEMORY).is_some_and(|limit| limit.soft > 0);
                self.ipc.of_mut(self.number).segments.lock(segment, Locking { locked: command == Command::Lock, lockable }, caller)?;
                Ok(0)
            }
            Command::Limits => {
                let (highest, record) = self.ipc.of(self.number).segments.limits(layout);
                self.write_all(at, &record)?;
                Ok(highest.into())
            }
            Command::Usage => {
                let segments = &self.ipc.of(self.number).segments;
                let resident = segments.backings().fold(0_u64, |total, backing| total.saturating_add(self.memory.space.sparse_resident(Object::Segment(backing.0))));
                let (highest, record) = segments.usage(layout, resident);
                self.write_all(at, &record)?;
                Ok(highest.into())
            }
            Command::Stat | Command::ByPlace | Command::AnyByPlace => {
                let view = self.view();
                let (answer, record) = self.ipc.of(self.number).segments.described(segment, command, layout, caller, view, self.pids.view(self.number))?;
                self.write_all(at, &record)?;
                Ok(answer.into())
            }
        }
    }

    /// 消えた組の内容を手放す。
    fn close_segment(&mut self, backing: Backing) -> Result<(), Failure> {
        Ok(self.memory.space.close_sparse(Object::Segment(backing.0))?)
    }

    /// 呼び出しで変わった対応づけを、組ごとに数える。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 対応づけの無くなった消す印の組は無い @test(processes_behave_like_linux)
    pub(in crate::calls) fn settle_segments(&mut self) -> Result<(), End> {
        let changes = self.memory.layout.take_changes();
        if changes.is_empty() {
            return Ok(());
        }
        let by = self.visit();
        for backing in self.ipc.settle(&changes, by) {
            self.memory.space.close_sparse(Object::Segment(backing.0))?;
        }
        Ok(())
    }
}
