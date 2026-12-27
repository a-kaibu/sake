//! ヒープの置き場所の覚え: 空いた範囲と使っているブロック。ゲストのメモリには触れず、番地を数えるだけ。Windows 実機との照合は
//! sake の guest/heap.c・guest/heapcreate.c の縦断試験。

use sake_geom::Span;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

pub mod walk;

#[cfg(kani)]
mod proofs;
/// 予約の中の確定した所を伸ばす。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Growth {
    /// 予約の終わり。
    pub end: u32,
    /// 確定した所の終わり。
    pub committed: u32,
    /// 置くブロックの大きさ。
    pub capacity: u32,
    /// 揃えのバイト数。
    pub align: u32,
    /// ページの大きさ。
    pub page: u32,
}

impl Growth {
    /// 新しく確定するバイト数 (ブロックと揃えの分を、ページの倍数へ切り上げる)。
    ///
    /// # 契約
    /// - 前: `page` は 2 の冪 @caller
    /// - 拒む: 32 ビットに収まらないか、予約の残りが足りなければ `None`
    /// - 後: `capacity + align` 以上の `page` の倍数 @test(tests::growth_fits_the_reservation)
    #[must_use]
    pub fn len(self) -> Option<u32> {
        let need = self.capacity.checked_add(self.align)?;
        let len = need.checked_add(self.page.wrapping_sub(1))? & !self.page.wrapping_sub(1);
        (len <= self.end.saturating_sub(self.committed)).then_some(len)
    }

    /// `len` バイト確定した後の、確定した所の終わり。
    ///
    /// # 契約
    /// - 後: `committed + len` (32 ビットの最大で止める) @test(tests::growth_fits_the_reservation)
    #[must_use]
    pub const fn after(self, len: u32) -> u32 {
        self.committed.saturating_add(len)
    }

    /// 空になることは無い。
    ///
    /// # 契約
    /// - 後: 伸ばせないときだけ真 @test(tests::growth_fits_the_reservation)
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len().is_none_or(|len| len == 0)
    }
}

/// ブロックの伸びた部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tail {
    /// ブロックの先頭。
    pub target: u32,
    /// 前の大きさ。
    pub old: u32,
    /// 今の大きさ。
    pub size: u32,
}

impl Tail {
    /// 0 で埋める範囲 (先頭と長さ)。縮むなら長さは 0。
    ///
    /// # 契約
    /// - 後: 先頭は `target + old`、長さは `size - old` (どちらも止める) @test(tests::the_tail_starts_after_the_old_bytes)
    #[must_use]
    pub const fn zeroed(self) -> Span<u32> {
        Span { start: self.target.saturating_add(self.old), len: self.size.saturating_sub(self.old) }
    }
}

#[cfg(test)]
mod tests;

/// 保存したブロックの容量が必ず割り切れる数 (最も小さい揃え)。
const SMALLEST_ALIGN: u32 = 8;

/// ゲストが頼んだブロックの大きさ (バイト)。`HeapSize` が返し、HEAP_ZERO_MEMORY の伸長が 0 にする範囲を決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
#[save(transparent)]
struct Requested(u32);

/// ブロックの確保容量 (揃えの倍数、1 以上)。値は [`Block::new`] からだけ作る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent, valid = |capacity: &Capacity| capacity.0 > 0 && capacity.0.is_multiple_of(SMALLEST_ALIGN))]
struct Capacity(u32);

/// ブロックの容量を揃える大きさ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// 8 バイト。
    Eight,
    /// 16 バイト。
    Sixteen,
}

impl Align {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 8 か 16 @test(capacities_match_wide_arithmetic)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Align::Eight => 8,
            Align::Sixteen => 16,
        }
    }
}

/// 一つのブロックの大きさ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Block {
    /// ゲストが最後に頼んだ大きさ。
    #[save(1)]
    size: Requested,
    /// 確保容量 (`size` 以上)。
    #[save(2)]
    capacity: Capacity,
}

impl Block {
    /// `size` バイトの要求を `align` の境に揃えて入れるブロック (0 バイトの要求も一つ分)。
    ///
    /// # 契約
    /// - 拒む: 揃えると 32 ビットを超えれば `None`
    /// - 後: 容量は `size` 以上の最も小さい `align` の倍数 (0 なら一つ分) @kani(heap_block_capacity) @test(capacities_match_wide_arithmetic)
    #[must_use]
    pub const fn new(size: u32, align: Align) -> Option<Block> {
        let least = if size == 0 { 1 } else { size };
        match least.checked_next_multiple_of(align.bytes()) {
            Some(capacity) => Some(Block { size: Requested(size), capacity: Capacity(capacity) }),
            None => None,
        }
    }

    /// ゲストが頼んだ大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの `size` @test(capacities_match_wide_arithmetic)
    #[must_use]
    pub const fn size(self) -> u32 {
        self.size.0
    }

    /// 確保容量。
    ///
    /// # 契約
    /// - 後: `size` 以上の揃えの倍数 @test(capacities_match_wide_arithmetic)
    #[must_use]
    pub const fn capacity(self) -> u32 {
        self.capacity.0
    }
}

/// 一つのヒープの覚え: 空いた範囲 (先頭から長さへ) と使っているブロック (先頭からブロックへ)、足した領域の先頭。
#[derive(Debug, Default, Save)]
pub struct Heap {
    #[save(1)]
    free: BTreeMap<u32, u32>,
    #[save(2)]
    used: BTreeMap<u32, Block>,
    #[save(3)]
    regions: BTreeSet<u32>,
}

impl Heap {
    /// 新しく確保した領域を空いた範囲に入れる。前後に別の領域が隣り合っていても、範囲はつながない: ブロックは一つの領域の
    /// 中に収まる。
    ///
    /// # 契約
    /// - 前: `region` は新しく確保した領域の全体 @caller
    /// - 後: 領域の先頭を覚え、その範囲を一つの空いた範囲に入れる @test(calls_match_the_byte_map)
    pub fn add_region(&mut self, region: Span<u32>) {
        self.regions.insert(region.start);
        self.release(region);
    }

    /// 空いた範囲を入れ、同じ領域の中の前後の空いた範囲とつなぐ。
    ///
    /// # 契約
    /// - 前: `freed` は使っているブロックとも空いた範囲とも重ならない @caller
    /// - 後: その範囲を空いた範囲に入れ、同じ領域の中で隣り合う空いた範囲を一つにする @test(calls_match_the_byte_map)
    pub fn release(&mut self, freed: Span<u32>) {
        let Span { mut start, mut len } = freed;
        if !self.regions.contains(&start)
            && let Some((&before, &size)) = self.free.range(..start).next_back()
            && before.saturating_add(size) == start
        {
            self.free.remove(&before);
            start = before;
            len = len.saturating_add(size);
        }
        let next = start.saturating_add(len);
        if !self.regions.contains(&next)
            && let Some(size) = self.free.remove(&next)
        {
            len = len.saturating_add(size);
        }
        self.free.insert(start, len);
    }

    /// `block` の容量の空いた範囲を先頭から探して取る。
    ///
    /// # 契約
    /// - 拒む: 足りる空いた範囲が無ければ `None` で何も変えない
    /// - 後: 最も低い足りる範囲の先頭から容量のバイトを使っているブロック `block` にし、その先頭を返す @test(calls_match_the_byte_map)
    pub fn take(&mut self, block: Block) -> Option<u32> {
        let len = block.capacity.0;
        let (&start, &size) = self.free.iter().find(|(_, size)| **size >= len)?;
        self.free.remove(&start);
        if size > len {
            self.free.insert(start.saturating_add(len), size.saturating_sub(len));
        }
        self.used.insert(start, block);
        Some(start)
    }

    /// `start` から始まる使っているブロック。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `None`
    /// - 後: そのブロックの大きさ @test(calls_match_the_byte_map)
    #[must_use]
    pub fn block(&self, start: u32) -> Option<Block> {
        self.used.get(&start).copied()
    }

    /// 使っているブロックを空いた範囲に戻す。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(calls_match_the_byte_map)
    pub fn free(&mut self, start: u32) -> bool {
        let Some(found) = self.used.remove(&start) else { return false };
        self.release(Span { start, len: found.capacity.0 });
        true
    }

    /// 使っているブロックを、動かさずに `block` の大きさにする。縮むときは余りを空いた範囲に戻し、伸びるときはすぐ後ろの空いた
    /// 範囲を使う。
    ///
    /// # 契約
    /// - 拒む: `start` が使っているブロックの先頭でなければ `None`。伸びる分が同じ領域のすぐ後ろに空いていなければ `false` で何も変えない
    /// - 後: ブロックを `block` にして `true` @test(calls_match_the_byte_map)
    pub fn resize_in_place(&mut self, start: u32, block: Block) -> Option<bool> {
        let have = self.used.get(&start)?.capacity.0;
        let want = block.capacity.0;
        if want <= have {
            self.used.insert(start, block);
            if want < have {
                self.release(Span { start: start.saturating_add(want), len: have.saturating_sub(want) });
            }
            return Some(true);
        }
        let next = start.saturating_add(have);
        let need = want.saturating_sub(have);
        let Some(&size) = self.free.get(&next).filter(|size| !self.regions.contains(&next) && **size >= need) else { return Some(false) };
        self.free.remove(&next);
        if size > need {
            self.free.insert(next.saturating_add(need), size.saturating_sub(need));
        }
        self.used.insert(start, block);
        Some(true)
    }

    /// 一番長い空いた範囲と `rest` の長い方 (HeapCompact の答え)。
    ///
    /// # 契約
    /// - 後: 空いた範囲と `rest` の最大 @test(calls_match_the_byte_map)
    #[must_use]
    pub fn longest_free(&self, rest: u32) -> u32 {
        largest(self.free.values().copied(), rest)
    }
}

/// 長さの並び `free` と `rest` の最大。
///
/// # 契約
/// - 後: どれよりも短くなく、そのどれか @kani(heap_largest_free) @test(calls_match_the_byte_map)
fn largest(free: impl Iterator<Item = u32>, rest: u32) -> u32 {
    free.fold(rest, u32::max)
}
