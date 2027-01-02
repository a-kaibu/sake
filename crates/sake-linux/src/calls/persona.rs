//! 呼んだスレッドの振る舞いの旗のシステムコール。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::persona::{Asked, ThirtyTwo};

use crate::abi::Abi;
use crate::calls::Service;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// personality(2)。
    ///
    /// # 契約
    /// - 拒む: uname の答えや番地の割り当てを変える旗は扱わない使い方。Arm64 の `PER_LINUX32` は EINVAL
    /// - 後: 呼ぶ前の旗。尋ねる値でなければ、旗は `asked` @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Failure>)]
    pub(super) fn personality(&mut self, asked: u32) -> Result<u64, Failure> {
        let before = self.thread.persona;
        let thirty_two = match self.abi {
            Abi::I386 | Abi::X64 => ThirtyTwo::Available,
            Abi::Arm64 => ThirtyTwo::Absent,
        };
        match before.asked(asked, thirty_two) {
            Asked::Kept(kept) => self.thread.persona = kept,
            Asked::Refused => return Err(Errno::Invalid.into()),
            Asked::Beyond => return Err(Failure::Unsupported(Case::Personality)),
        }
        Ok(before.value().into())
    }
}
