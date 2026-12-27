//! ブロックの確保・解放・伸縮。

use sake_geom::Span;
use sake_mem::guest::{PageLen, Va, host_len};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Arena, Which, align, broken};
use crate::memory::heap::{Block, Growth, Tail};
use crate::memory::pages::PAGE;
use crate::memory::regions::Region;
use crate::memory::space::{Origin, Vm};

/// 一度に取る領域の大きさ。
const CHUNK: u32 = 1024 * 1024;

/// `HeapReAlloc` の求め。
#[derive(Clone, Copy, Debug)]
pub struct Resizing {
    /// 新しい大きさ。
    pub size: u32,
    /// 伸びた所を 0 にする。
    pub zeroed: bool,
    /// ブロックを動かしてよい。
    pub may_move: bool,
}

impl Arena<'_> {
    pub(crate) fn vm(&mut self) -> Vm<'_> {
        Vm { space: &mut *self.space, mapper: &mut *self.process }
    }

    pub(crate) fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut *self.process, self.id)
    }

    fn place(&mut self, which: Which, block: Block) -> Result<Option<u32>, Halt> {
        if let Some(start) = self.heaps.heap_mut(which)?.take(block) {
            return Ok(Some(start));
        }
        if let Which::Made(handle) = which
            && let Some(start) = self.commit_more(handle, block)?
        {
            return Ok(Some(start));
        }
        if let Which::Made(handle) = which
            && !self.heaps.made.get(&handle).ok_or(broken("作ったヒープでない"))?.growable
        {
            return Ok(None);
        }
        let Some(chunk) = PageLen::covering(block.capacity().max(CHUNK)) else { return Ok(None) };
        let Ok(base) = self.vm().allocate(chunk.get(), Origin::Heap)? else { return Ok(None) };
        if let Which::Made(handle) = which
            && let Some(made) = self.heaps.made.get_mut(&handle)
        {
            made.regions.push(base);
        }
        let heap = self.heaps.heap_mut(which)?;
        heap.add_region(Span { start: base, len: chunk.get() });
        Ok(heap.take(block))
    }

    fn commit_more(&mut self, handle: u32, block: Block) -> Result<Option<u32>, Halt> {
        let reserved = self.heaps.made.get(&handle).ok_or(broken("作ったヒープでない"))?.reserved;
        let growth = Growth { end: reserved.end, committed: reserved.committed, capacity: block.capacity(), align: align(self.word).bytes(), page: PAGE };
        let Some(len) = growth.len() else { return Ok(None) };
        if self.vm().commit_reserved(Region { base: reserved.committed, len })?.is_err() {
            return Ok(None);
        }
        let made = self.heaps.made.get_mut(&handle).ok_or(broken("作ったヒープでない"))?;
        made.reserved.committed = growth.after(len);
        made.heap.release(Span { start: reserved.committed, len });
        Ok(made.heap.take(block))
    }

    fn zero(&mut self, range: Span<u32>) -> Result<(), Halt> {
        let bytes = vec![0_u8; host_len(range.len)];
        self.guest().write(Va::new(range.start), &bytes).map_err(|_| broken("ヒープの領域へ書けない"))
    }

    /// `size` バイトのブロックを確保する。取れなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn alloc(&mut self, which: Which, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        let Some(block) = Block::new(size, align(self.word)) else { return Ok(None) };
        let Some(start) = self.place(which, block)? else { return Ok(None) };
        if zeroed {
            self.zero(Span { start, len: size })?;
        }
        Ok(Some(start))
    }

    /// `start` のブロックの大きさを変える。動かせば中身を写す。取れなければ `None` (何も変えない)。
    ///
    /// # Errors
    /// `start` がブロックでないか、kome の失敗。
    pub fn resize(&mut self, which: Which, start: u32, Resizing { size, zeroed, may_move }: Resizing) -> Result<Option<u32>, Halt> {
        let word = self.word;
        let heap = self.heaps.heap_mut(which)?;
        let old = heap.block(start).ok_or(broken("ヒープのブロックでない"))?;
        let Some(new) = Block::new(size, align(word)) else { return Ok(None) };
        let target = if heap.resize_in_place(start, new).ok_or(broken("ヒープのブロックでない"))? {
            start
        } else if !may_move {
            return Ok(None);
        } else {
            let Some(moved) = self.place(which, new)? else { return Ok(None) };
            let mut bytes = vec![0_u8; host_len(old.size().min(size))];
            let mut guest = self.guest();
            guest
                .read_into(Va::new(start), &mut bytes)
                .and_then(|()| guest.write(Va::new(moved), &bytes))
                .map_err(|_| broken("ヒープの領域を写せない"))?;
            self.heaps.heap_mut(which)?.free(start);
            moved
        };
        if zeroed && size > old.size() {
            self.zero(Tail { target, old: old.size(), size }.zeroed())?;
        }
        Ok(Some(target))
    }

    /// `start` のブロックを返す。ブロックでなければ何も変えず `false`。
    ///
    /// # Errors
    /// ヒープが無い。
    pub fn free(&mut self, which: Which, start: u32) -> Result<bool, Halt> {
        Ok(self.heaps.heap_mut(which)?.free(start))
    }
}
