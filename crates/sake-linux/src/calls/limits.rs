//! 資源の上限 (`getrlimit`・`setrlimit`・`prlimit64`)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::memory_lock::{self, Allowance, Pages};
use sake_linux_core::remap::Stretch;
use sake_linux_core::limits::{DATA, DESCRIPTOR_COUNT, Declined, FILE_SIZE, LOCKED_MEMORY, Limit, SPACE, STACK, UNLIMITED};

use crate::calls::Service;
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// スレッドの番号の上限 (PID_MAX_LIMIT)。
const PROCESS_LIMIT: u32 = 4 * 1024 * 1024;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 資源 `resource` の、今のプロセスの上限。
    fn held_limit(&self, resource: u32) -> Result<Limit, Failure> {
        Ok(self.process.limits.get(resource).ok_or(Errno::Invalid)?)
    }

    /// getrlimit(2)。`most` は `long` の欄で表す最大。
    ///
    /// # 契約
    /// - 拒む: 無い資源なら EINVAL、書けない番地なら EFAULT
    /// - 後: `at` に、今の上限と上げられる上限。`most` より大きければ `most` @test(runtime_calls_match_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u32, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn limit(&mut self, resource: u32, at: u64, most: u64) -> Result<u64, Failure> {
        let Limit { soft, hard } = self.held_limit(resource)?;
        let bytes = self.abi.encode(&[soft.min(most), hard.min(most)]);
        if self.memory.copy_out(at, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// setrlimit(2)。欄は `long` で、全ての 1 は上限なし。
    ///
    /// # 契約
    /// - 拒む: 読めない番地なら EFAULT、他は [`sake_linux_core::limits::Limits::set`] の理由
    /// - 後: 資源の上限は読んだ値 @test(sake-linux::native processes_behave_like_linux)
    pub(super) fn set_limit(&mut self, resource: u32, at: u64) -> Result<u64, Failure> {
        let word = self.abi.word();
        let bytes = self.read_all(at, word.saturating_mul(2))?;
        let none = self.abi.width().last().get();
        let words: Vec<u64> = self.abi.decode(&bytes).into_iter().map(|value| if value == none { UNLIMITED } else { value }).collect();
        let [soft, hard] = words.as_slice() else { return Err(state("上限の欄").into()) };
        self.change_limit(resource, Limit { soft: *soft, hard: *hard })?;
        Ok(0)
    }

    /// prlimit64(2)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、無いプロセスなら ESRCH、他は [`sake_linux_core::limits::Limits::set`] の理由。他のプロセスの上限と、守らせていない資源の今の上限を替えるのは扱わない使い方
    /// - 後: `old` があれば、そこに前の今の上限と上げられる上限。`new` があれば、資源の上限はその値 @test(sake-linux::native processes_behave_like_linux)
    /// - 失敗: 変えうる self.process, self.disk, self.memory — 上限を替えた後で、前の値を書けない
    #[flux_rs::spec(fn(&mut Self, u32, u32, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn limits(&mut self, process: u32, resource: u32, new: u64, old: u64) -> Result<u64, Failure> {
        let new = self.given(new, 16)?;
        if process > PROCESS_LIMIT {
            return Err(Errno::NoProcess.into());
        }
        let process = self.named(process)?;
        if process != 0 && process != self.identity().process && process != self.number {
            return Err(Failure::Unsupported(Case::OtherProcess));
        }
        let Limit { soft, hard } = self.held_limit(resource)?;
        if let Some(bytes) = new {
            let (words, _) = bytes.as_chunks::<8>();
            let [soft, hard] = words else { return Err(state("上限の欄").into()) };
            self.change_limit(resource, Limit { soft: u64::from_le_bytes(*soft), hard: u64::from_le_bytes(*hard) })?;
        }
        self.give(old, &[soft.to_le_bytes(), hard.to_le_bytes()].concat())
    }

    /// 今のプロセスが固定してよい量。
    pub(in crate::calls) const fn allowance(&self) -> Allowance {
        Allowance { limit: self.process.limits.locked_memory(), privileged: self.identity().superuser() }
    }

    /// mlock(2) と mlock2(2)。`flags` は `mlock2` の旗。
    pub(super) fn lock_memory(&mut self, at: u64, length: u64, flags: u32) -> Result<u64, Failure> {
        let populate = memory_lock::populate(flags)?;
        let allowance = self.allowance();
        self.memory.lock_memory(Pages::touching(Stretch { at: self.abi.untagged(at), length }), populate, allowance)
    }

    /// munlock(2)。
    pub(super) fn unlock_memory(&mut self, at: u64, length: u64) -> Result<u64, Failure> {
        self.memory.unlock_memory(Pages::touching(Stretch { at: self.abi.untagged(at), length }))
    }

    fn change_limit(&mut self, resource: u32, wanted: Limit) -> Result<(), Failure> {
        let privileged = self.identity().superuser();
        match self.process.limits.set(resource, wanted, privileged) {
            Ok(()) => {}
            Err(Declined::Errno(errno)) => return Err(errno.into()),
            Err(Declined::Unenforced) => return Err(Failure::Unsupported(Case::ChangeLimit)),
        }
        if resource == DESCRIPTOR_COUNT {
            self.disk.files.set_descriptor_limit(wanted.soft);
        }
        if resource == FILE_SIZE {
            self.disk.files.set_file_size_limit(wanted.soft);
        }
        if matches!(resource, DATA | SPACE | STACK) {
            self.memory.obey(&self.process.limits);
        }
        if resource == LOCKED_MEMORY {
            let allowance = self.allowance();
            self.memory.allow_locks(allowance);
        }
        Ok(())
    }
}
