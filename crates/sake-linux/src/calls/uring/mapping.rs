//! 輪の記述子の `mmap`。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::region;
use sake_process::space::page_up;

use crate::calls::{Failure, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::FileMap;

/// `MAP_TYPE` のうちの `MAP_SHARED` と `MAP_SHARED_VALIDATE`。
const TYPE: u32 = 0xF;
const SHARED: u32 = 1;
const VALIDATED: u32 = 3;
/// 大きなページ、下へ伸びる指定、メモリに留める指定。
const UNHELD: u32 = 0x4_0000 | 0x2000 | 0x100;
/// `PROT_EXEC`。
const EXECUTE: u32 = 4;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 輪 `number` の `mmap`。
    ///
    /// # 契約
    /// - 拒む: 長さが 0 なら EINVAL、実行の権限は EPERM。決まった番地、分け合わない指定、輪より長い長さは扱わない使い方。他の位置は EINVAL
    /// - 後: 輪か要求の並びを置いた番地 @test(uring::rings_behave_like_linux)
    pub(in crate::calls) fn map_queue(&mut self, number: u64, request: FileMap) -> Result<u64, Failure> {
        let FileMap { at, len, bits, flags, offset, .. } = request;
        if len == 0 {
            return Err(Errno::Invalid.into());
        }
        let shared = matches!(flags & TYPE, SHARED | VALIDATED);
        if at != 0 || !shared || flags & UNHELD != 0 {
            return Err(Failure::Unsupported(Case::RingMapping));
        }
        let region = region(offset).ok_or(Errno::Invalid)?;
        let layout = self.rings.get(number).ok_or(state("輪が無い"))?.ring.layout();
        let span = page_up(len);
        if span > layout.pages(region.part()) {
            return Err(Failure::Unsupported(Case::RingMapping));
        }
        if bits & EXECUTE != 0 {
            return Err(Errno::NotPermitted.into());
        }
        self.memory.attach_queue(number, region.part().index(), span, bits)
    }
}
