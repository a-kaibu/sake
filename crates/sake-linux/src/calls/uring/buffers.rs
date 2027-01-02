//! 登録したバッファ: ページの固定と解除、固定の読み書き。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::memory_lock::Allowance;
use sake_linux_core::uring::{Buffer, Completion, Direction, Offset, Operation, Registration, TransferFlags, Vector, Verdict, Wanted, admits_buffers, listed_length};
use sake_process::space::{PAGE_BYTES, Pinned};

use super::perform::negative;
use crate::calls::{Failure, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;

/// 固定したページを読み書きの間だけ置く番地の下限。
const LOWEST: u64 = 0x1_0000;

/// 固定したバッファの一つ。
#[derive(Debug)]
pub(super) struct Fixed {
    /// 固定の番号。待つ要求が指す。
    pub(super) id: u64,
    region: Registration,
    pub(super) pinned: Pinned,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `IORING_REGISTER_BUFFERS`。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EFAULT・EBUSY・EINVAL・EFAULT・EOVERFLOW・ENOMEM。ファイルを映した所は扱わない使い方
    /// - 後: 枠ごとにページを固定した @test(uring::rings_use_registered_buffers_like_linux)
    pub(super) fn register_buffers(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument == 0 {
            return Err(Errno::BadAddress.into());
        }
        if self.rings.get(number).ok_or(state("輪が無い"))?.buffers.is_some() {
            return Err(Errno::Busy.into());
        }
        admits_buffers(count)?;
        self.ring_sweep()?;
        let (mut slots, mut refused) = (Vec::new(), None);
        for index in 0..count {
            match self.buffer_slot(number, argument, index, &slots) {
                Ok(slot) => slots.push(slot),
                Err(other) => {
                    refused = Some(other);
                    break;
                }
            }
        }
        if let Some(refused) = refused {
            for fixed in slots.into_iter().flatten() {
                self.memory.space.unpin(fixed.pinned)?;
            }
            return Err(refused);
        }
        self.rings.get_mut(number).ok_or(state("輪が無い"))?.buffers = Some(slots);
        Ok(0)
    }

    /// `IORING_UNREGISTER_BUFFERS`。
    ///
    /// # 契約
    /// - 拒む: `argument` か `count` が 0 でなければ EINVAL、登録していなければ ENXIO
    /// - 後: 表は無い。待つ要求の指すページは、要求が終わるまで残る @test(uring::rings_use_registered_buffers_like_linux)
    pub(super) fn unregister_buffers(&mut self, number: u64, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument != 0 || count != 0 {
            return Err(Errno::Invalid.into());
        }
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let table = instance.buffers.take().ok_or(Errno::NothingThere)?;
        instance.retired.extend(table.into_iter().flatten());
        self.ring_sweep()?;
        Ok(0)
    }

    /// 登録を解いて、どの待つ要求も指していないページの固定を放す。
    pub(super) fn ring_sweep(&mut self) -> Result<(), Failure> {
        for pinned in self.rings.unused() {
            self.memory.space.unpin(pinned)?;
        }
        Ok(())
    }

    /// `argument` の並びの `index` 番目の `struct iovec` のバッファを固定する。`earlier` は、この登録でそれまでに固定したもの。
    fn buffer_slot(&mut self, number: u64, argument: u64, index: u32, earlier: &[Option<Fixed>]) -> Result<Option<Fixed>, Failure> {
        let size = self.abi.word().saturating_mul(2);
        let at = argument.saturating_add(u64::from(index).saturating_mul(u64::try_from(size).map_err(|_| state("並びの要素の大きさ"))?));
        let bytes = self.read_all(at, size)?;
        let words = self.abi.decode(&bytes);
        let [base, length] = words.as_chunks::<2>().0.first().copied().ok_or(state("読んだ長さが違う"))?;
        let Some(region) = (Vector { base, length }).region()? else { return Ok(None) };
        let pages = region.pages();
        self.writable(&pages)?;
        if self.memory.maps_files(&pages) {
            return Err(Failure::Unsupported(Case::FileMapping));
        }
        let held = earlier.iter().flatten().fold(self.rings.pinned_bytes(), |sum, fixed| sum.saturating_add(fixed.pinned.length()));
        let privileged = self.rings.get(number).ok_or(state("輪が無い"))?.unlimited;
        if !(Allowance { privileged, ..self.allowance() }).holds(held.saturating_add(pages.end.saturating_sub(pages.start))) {
            return Err(Errno::NoMemory.into());
        }
        let pinned = self.memory.space.pin(&pages)?;
        Ok(Some(Fixed { id: self.rings.number_pin(), region, pinned }))
    }

    /// `address` の `struct iovec` の長さの欄。
    fn iovec_length(&mut self, address: u64) -> Result<u64, Failure> {
        let bytes = self.read_all(address, self.abi.word().saturating_mul(2))?;
        self.abi.decode(&bytes).get(1).copied().ok_or(state("読んだ長さが違う").into())
    }

    /// `pages` の全てのページに内容を置き、書けることを確かめる (`FOLL_WRITE`)。
    pub(super) fn writable(&mut self, pages: &std::ops::Range<u64>) -> Result<(), Failure> {
        let mut page = pages.start;
        while page < pages.end {
            let mut byte = [0];
            if self.memory.copy_in(page, &mut byte)? < byte.len() || self.memory.copy_out(page, &byte)? < byte.len() {
                return Err(Errno::BadAddress.into());
            }
            page = page.saturating_add(PAGE_BYTES);
        }
        Ok(())
    }

    /// 固定の読み書きの要求の、バッファの枠と範囲を確かめて、固定したページを指す形にする。枠が表の外なら EFAULT で断る。
    /// 組から選ぶ readv は、`struct iovec` の長さを読む。
    pub(super) fn ring_resolve(&mut self, number: u64, verdict: Verdict) -> Result<Verdict, Failure> {
        if let Verdict::Perform { operation: Operation::Transfer { direction, descriptor, offset, buffer: Buffer::Listed { group, address }, flags }, user_data, quiet, fixed } = verdict {
            let length = match self.iovec_length(address) {
                Ok(listed) => listed_length(listed, self.ring_word()),
                Err(Failure::Errno(refused)) => Err(refused),
                Err(other) => return Err(other),
            };
            return Ok(match length {
                Ok(length) => {
                    let buffer = Buffer::Selected { group, length, vector: true };
                    Verdict::Perform { operation: Operation::Transfer { direction, descriptor, offset, buffer, flags }, user_data, quiet, fixed }
                }
                Err(refused) => Verdict::Refused(Completion { user_data, result: negative(refused), flags: 0, chain: None, hidden: false }),
            });
        }
        let Verdict::Perform { operation: Operation::Transfer { direction, descriptor, offset, buffer: Buffer::Fixed { address, length, index }, flags }, user_data, quiet, fixed } = verdict else { return Ok(verdict) };
        let instance = self.rings.get(number).ok_or(state("輪が無い"))?;
        let Some(slot) = instance.buffers.as_ref().and_then(|table| table.get(usize::from(index))) else {
            return Ok(Verdict::Refused(Completion { user_data, result: negative(Errno::BadAddress), flags: 0, chain: None, hidden: false }));
        };
        // (空の枠と、バッファに収まらない範囲は、行うときに EFAULT)
        let (pin, at) = match slot {
            Some(held) => match held.region.within(Wanted { address, length: length.into() }) {
                Ok(at) => (Some(held.id), at),
                Err(_) => (None, 0),
            },
            None => (None, 0),
        };
        let buffer = Buffer::Pinned { pin, offset: at, length };
        Ok(Verdict::Perform { operation: Operation::Transfer { direction, descriptor, offset, buffer, flags }, user_data, quiet, fixed })
    }

    /// 固定したページの読み書き。読み書きの間だけ、空いている番地にページを置く。
    ///
    /// # 契約
    /// - 拒む: [`Service::ring_transfer`] と同じ
    /// - 後: 置いた番地は外した @test(uring::rings_use_registered_buffers_like_linux)
    pub(super) fn ring_pinned(&mut self, direction: Direction, fd: i32, offset: Offset, flags: TransferFlags, (id, at, length): (u64, u64, u32)) -> Result<u64, Failure> {
        let pinned = self.rings.pinned(id).ok_or(state("固定したページが無い"))?;
        let within = LOWEST..self.abi.task_end();
        let shown = self.memory.space.show_pinned(pinned, &within)?.ok_or(Errno::NoMemory)?;
        let buffer = Buffer::One { address: shown.start.saturating_add(at), length };
        let moved = self.ring_transfer(direction, fd, offset, buffer, flags);
        self.memory.space.unmap(&shown)?.map_err(|resource| Failure::from(sake_process::abort::Abort::Limit(resource)))?;
        moved
    }
}
