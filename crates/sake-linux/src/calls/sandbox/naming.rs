//! `prctl(PR_SET_VMA)`: 無名のメモリに名前を付ける。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::maps::{AnonName, NAME_LIMIT};

use super::{Failure, Outcome, Service};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `PR_SET_VMA`。名前の文字列を読んでから、範囲に付ける。命令は名前を付ける 0 だけがある。
    ///
    /// # 契約
    /// - 拒む: 他の命令と、長すぎるか使えない文字の名前は EINVAL、読めなければ EFAULT。範囲は [`ProcessMemory::name_memory`]
    /// - 後: 名前が 0 番地なら外す @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — 断る範囲の前までは付けている
    pub(super) fn name_anonymous(&mut self, option: u64, at: u64, len: u64, name: u64) -> Result<Outcome, Failure> {
        if option != 0 {
            return Err(Errno::Invalid.into());
        }
        let label = if name == 0 {
            None
        } else {
            let mut text = [0; NAME_LIMIT];
            let copied = self.memory.copy_in(name, &mut text)?;
            let read = text.get(..copied).ok_or_else(|| state("読めた名前の長さ"))?;
            let Some(ends) = read.iter().position(|byte| *byte == 0) else {
                return Err(if copied < text.len() { Errno::BadAddress } else { Errno::Invalid }.into());
            };
            let bytes = read.get(..ends).ok_or_else(|| state("名前の長さ"))?;
            Some(AnonName::new(bytes).ok_or(Errno::Invalid)?)
        };
        self.memory.name_memory(at, len, label).map(Outcome::Answer)
    }
}
