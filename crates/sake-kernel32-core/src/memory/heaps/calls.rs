//! `HeapAlloc` などの答え。ヒープの錠を待つのは呼ぶ側が先に済ませる。

use sake_geom::Span;
use sake_mem::guest::{To, align_up};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::arena::Resizing;
use super::{Arena, Target, HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, Made, PROCESS_HEAP, Reserved, Which, broken};
use crate::cases::Kernel32Case;
use crate::counts::Remaining;
use crate::memory::heap::Heap;
use crate::memory::pages::PAGE;
use crate::memory::regions::Region;
use crate::memory::space::Origin;
use crate::memory::space::take::Reserving;

const HEAP_GENERATE_EXCEPTIONS: u32 = 0x0000_0004;
const COMPACT_FLAGS: u32 = 0x8004_001F;
/// 作ったヒープの見出しの大きさ。
pub(crate) const HEADER: u32 = PAGE;
const GROWABLE_RESERVE: u32 = 0x1_0000;
const GRANULE: u32 = 0x1_0000;

/// `HeapReAlloc` のブロックと大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Reallocated {
    /// `lpMem`。
    pub block: u32,
    /// `dwBytes`。
    pub size: u32,
}

/// `HeapCreate` の引数。
#[derive(Clone, Copy, Debug)]
pub struct Created {
    /// `flOptions`。
    pub options: u32,
    /// `dwInitialSize`。
    pub initial: u32,
    /// `dwMaximumSize`。
    pub maximum: u32,
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

impl Arena<'_> {
    /// 確保に失敗した時の答え。例外を上げるヒープは測っていない。
    fn out_of_memory(&self, which: Which) -> Result<Answer, Halt> {
        match which {
            Which::Made(handle) if self.heaps.made.get(&handle).is_some_and(|made| made.raises) => Err(refused(Kernel32Case::HeapFailureException)),
            Which::Made(_) | Which::Process => Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)),
        }
    }

    /// `HeapAlloc`。
    ///
    /// # Errors
    /// 測っていない使い方は [`Halt::Refused`]。
    pub fn heap_alloc(&mut self, target @ Target { heap: _, flags }: Target, size: u32) -> Result<Answer, Halt> {
        let which = self.heaps.which(target)?;
        match self.alloc(which, size, flags & HEAP_ZERO_MEMORY != 0)? {
            Some(start) => Ok(Answer::new(start)),
            None => self.out_of_memory(which),
        }
    }

    /// `HeapReAlloc`。
    ///
    /// 容量が足りるか後ろが空いていればその場で、他は同じヒープの新しいブロックへ前の中身 (前に頼まれた大きさと
    /// 新しい大きさの小さい方) を写してから前を解放する。`HEAP_ZERO_MEMORY` は容量が変わらなくても
    /// `[前に頼まれた大きさ, 新しい大きさ)` を 0 にする。確保できなければ NULL で、前のブロックは残る (guest/heapcreate.golden)。
    ///
    /// # Errors
    /// 測っていない使い方は [`Halt::Refused`]。
    pub fn heap_re_alloc(&mut self, target @ Target { heap: _, flags }: Target, Reallocated { block, size }: Reallocated) -> Result<Answer, Halt> {
        let which = self.heaps.which(target)?;
        if self.heaps.size(which, block).is_none() {
            return Err(refused(Kernel32Case::NotThisHeapBlock));
        }
        match self.resize(which, block, Resizing { size, zeroed: flags & HEAP_ZERO_MEMORY != 0, may_move: true })? {
            Some(start) => Ok(Answer::new(start)),
            None => self.out_of_memory(which),
        }
    }

    /// `HeapSize`。
    ///
    /// # Errors
    /// このヒープのブロックでない番地は [`Halt::Refused`]。
    pub fn heap_size(&self, target: Target, block: u32) -> Result<Answer, Halt> {
        let which = self.heaps.which(target)?;
        self.heaps.size(which, block).map(Answer::new).ok_or(refused(Kernel32Case::NotThisHeapBlock))
    }

    /// `HeapFree`。
    ///
    /// # Errors
    /// このヒープのブロックでない番地は [`Halt::Refused`]。
    pub fn heap_free(&mut self, target: Target, block: u32) -> Result<Answer, Halt> {
        let which = self.heaps.which(target)?;
        if block != 0 && !self.free(which, block)? {
            return Err(refused(Kernel32Case::NotThisHeapBlock));
        }
        Ok(Answer::new(TRUE))
    }

    /// `HeapValidate`。
    ///
    /// NULL (ヒープの全体) か使っているブロックの先頭なら TRUE、ブロックの途中・他のヒープのブロック・解放した
    /// ブロックは FALSE。最後のエラーは変えない (guest/kernmisc.golden の heap.*)。
    ///
    /// # Errors
    /// 測っていない使い方は [`Halt::Refused`]。
    pub fn heap_validate(&self, target: Target, block: u32) -> Result<Answer, Halt> {
        let which = self.heaps.which(target)?;
        let sound = block == 0 || self.heaps.size(which, block).is_some();
        Ok(Answer::new(if sound { TRUE } else { FALSE }))
    }

    /// `HeapCompact`。
    ///
    /// 空いた範囲は解放のたびに隣とつないであるので、まとめる仕事は残っていない。答えは空いた範囲と初めの区画の
    /// 確定していない残りの一番長いもので、Windows とは見出しと区画の並びの分だけ違う (実機でも実行のたびに変わる)。
    /// 答えを変えないと測った旗は guest/heapcompact.golden の flags.*。
    ///
    /// # Errors
    /// 測っていない使い方は [`Halt::Refused`]。
    pub fn heap_compact(&self, Target { heap, flags }: Target) -> Result<Answer, Halt> {
        if flags & !COMPACT_FLAGS != 0 {
            return Err(refused(Kernel32Case::OtherHeapFlags));
        }
        let longest = match self.heaps.which(Target { heap, flags: 0 })? {
            Which::Process => self.heaps.process.longest_free(0),
            Which::Made(handle) => {
                let made = self.heaps.made.get(&handle).ok_or(broken("作ったヒープでない"))?;
                made.heap.longest_free(Remaining { total: made.reserved.end, done: made.reserved.committed }.left())
            }
        };
        if longest == 0 { Err(refused(Kernel32Case::HeapWithoutFreeSpace)) } else { Ok(Answer::new(longest)) }
    }

    fn reserved(&mut self, asked: Reserving) -> Result<u32, Halt> {
        self.vm().reserve_committing(asked, Origin::CreatedHeap)?.map_err(|_| refused(Kernel32Case::SlotsExhausted))
    }

    /// ヒープの区画を取る。区画の先頭がハンドルになるので、プロセスのヒープのハンドルと同じ番地は使わない。
    fn region(&mut self, asked: Reserving) -> Result<u32, Halt> {
        let base = self.reserved(asked)?;
        if base != PROCESS_HEAP {
            return Ok(base);
        }
        let other = self.reserved(asked);
        self.vm().release(base)?;
        other
    }

    /// `HeapCreate`。
    ///
    /// `HEAP_GENERATE_EXCEPTIONS` は覚えるだけで、確保が成功する間の答えを変えない (guest/heapcreate.golden の raises)。
    ///
    /// # Errors
    /// 測っていない使い方は [`Halt::Refused`]。
    pub fn heap_create(&mut self, Created { options, initial, maximum }: Created) -> Result<Answer, Halt> {
        if options & !(HEAP_NO_SERIALIZE | HEAP_GENERATE_EXCEPTIONS) != 0 {
            return Err(refused(Kernel32Case::OtherHeapOption));
        }
        let growable = maximum == 0;
        let over = || refused(Kernel32Case::SizeOver32Bits);
        let commit = align_up(initial, To(PAGE)).ok_or_else(over)?.max(HEADER);
        let len = if growable {
            align_up(initial, To(GRANULE)).and_then(|granules| granules.checked_add(GROWABLE_RESERVE)).ok_or_else(over)?
        } else {
            align_up(initial.max(maximum), To(PAGE)).ok_or_else(over)?
        };
        if !growable && len <= HEADER {
            return Err(refused(Kernel32Case::FixedHeapUnderOnePage));
        }
        let base = self.region(Reserving { len, commit })?;
        let mut heap = Heap::default();
        if commit > HEADER {
            heap.release(Span { start: base.saturating_add(HEADER), len: commit.saturating_sub(HEADER) });
        }
        let reserved = Reserved { committed: Region { base, len: commit }.clamped_end(), end: Region { base, len }.clamped_end() };
        let made = Made { heap, regions: vec![base], growable, raises: options & HEAP_GENERATE_EXCEPTIONS != 0, reserved, unserialized: options & HEAP_NO_SERIALIZE != 0, low_fragmentation: false };
        self.heaps.made.insert(base, made);
        Ok(Answer::new(base))
    }

    /// `HeapDestroy`。
    ///
    /// # Errors
    /// 作ったヒープでないハンドルは [`Halt::Refused`]。
    pub fn heap_destroy(&mut self, heap: u32) -> Result<Answer, Halt> {
        let made = self.heaps.made.remove(&heap).ok_or(refused(Kernel32Case::NotCreatedHeap))?;
        for region in made.regions {
            self.vm().release(region)?;
        }
        Ok(Answer::new(TRUE))
    }
}
