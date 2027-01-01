//! `malloc` の一族。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::heap::Alignment;
use sake_mem::guest::len64;
use sake_geom::Span;
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_process::input::Input;
use super::super::{Service, Stop};
use crate::end::Case;
use crate::mman::{Failure as Unmapped, Request};
use super::NO_MEMORY;

/// 帳簿に一度に足す長さ。
const ARENA: u64 = 1 << 20;

/// これ以上の長さは、どの macOS にも無いので NULL。
const NEVER: u64 = 1 << 62;

/// 確かめた長さの上限より大きく、[`NEVER`] より小さい長さは、確かめていない。
const MOST: u64 = 1 << 32;

/// 匿名の私的な対応づけの旗 (`MAP_ANON | MAP_PRIVATE`) と、読み書きの権限。
const ANONYMOUS: u32 = 0x1002;

const READ_WRITE: u32 = 3;

const INVALID: u8 = 22;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `size` バイトの塊。置けなければ errno を書いて NULL (0)。
    pub(in crate::calls) fn allocate(&mut self, size: u64) -> Result<u64, Stop> {
        self.allocate_at_multiple(size, 1)
    }

    /// `posix_memalign(&block, alignment, size)`。errno は残さず、戻り値で答える。
    pub(super) fn aligned_block(&mut self, out: u64, alignment: u64, size: u64) -> Result<u64, Stop> {
        // (0 の揃え方と、大きすぎる揃え方は確かめていない)
        if alignment == 0 || alignment > MOST {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        if !alignment.is_power_of_two() || !alignment.is_multiple_of(8) {
            return Ok(u64::from(INVALID));
        }
        if size >= NEVER {
            return Ok(u64::from(NO_MEMORY));
        }
        let at = self.allocate_at_multiple(size, alignment)?;
        if at == 0 {
            return Ok(u64::from(NO_MEMORY));
        }
        self.store(out, &at.to_le_bytes())?;
        Ok(0)
    }

    /// `alignment` の倍数の番地の塊。置けなければ errno を書いて NULL (0)。
    fn allocate_at_multiple(&mut self, size: u64, alignment: u64) -> Result<u64, Stop> {
        if size >= NEVER {
            return self.set_errno(NO_MEMORY).map(|()| 0);
        }
        if size > MOST {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        if let Some(at) = self.libc.heap.allocate_aligned(size, Alignment(alignment)) {
            return Ok(at);
        }
        // (長さは MOST 以下なので、頁に切り上げられる)
        let arena = size.saturating_add(alignment).max(ARENA).next_multiple_of(0x1000);
        let request = Request { at: 0, size: arena, protection: READ_WRITE, flags: ANONYMOUS, fd: -1, offset: 0 };
        match self.memory.map(self.files, request) {
            Ok(at) => self.libc.heap.add(Span { start: at, len: arena }),
            Err(Unmapped::Refused(_)) => return self.set_errno(NO_MEMORY).map(|()| 0),
            Err(other) => return Err(other.into()),
        }
        self.libc.heap.allocate_aligned(size, Alignment(alignment)).ok_or(Stop::Unmeasured(Case::Heap))
    }

    /// `at` から `size` バイトを 0 にする。
    pub(in crate::calls) fn clear(&mut self, at: u64, size: u64) -> Result<(), Stop> {
        let zeros = [0; 0x1000];
        let mut done = 0;
        while done < size {
            let piece = usize::clamped(size.saturating_sub(done)).min(zeros.len());
            let data = zeros.get(..piece).absent(Absent::PastEnd, &zeros);
            if self.memory.copy_out(self.files, at.wrapping_add(done), data)? < data.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
            done = done.saturating_add(len64(data.len()));
        }
        Ok(())
    }

    pub(super) fn reallocate(&mut self, at: u64, size: u64) -> Result<u64, Stop> {
        if at == 0 {
            return self.allocate(size);
        }
        let old = self.libc.heap.size_of(at).ok_or(Stop::Unmeasured(Case::Heap))?;
        let new = self.allocate(size)?;
        if new != 0 {
            let kept = usize::try_from(old.min(size)).map_err(|_| Stop::Unmeasured(Case::Heap))?;
            let data = self.take(at, kept)?;
            if data.len() < kept || self.memory.copy_out(self.files, new, &data)? < data.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
            self.libc.heap.release(at);
        }
        Ok(new)
    }

    /// `strdup`: 文字列と 0 の写し。
    pub(super) fn duplicate(&mut self, at: u64) -> Result<u64, Stop> {
        let mut text = self.whole(at)?;
        text.push(0);
        let copy = self.allocate(len64(text.len()))?;
        if copy != 0 && self.memory.copy_out(self.files, copy, &text)? < text.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(copy)
    }
}
