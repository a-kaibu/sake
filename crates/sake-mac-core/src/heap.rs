//! `malloc` の確保の帳簿。ゲストのメモリを知らない計算で、番地の範囲だけを扱う。
//!
//! 実行の側が匿名の対応づけを [`Heap::add`] で足し、帳簿はその中から [`ALIGNMENT`] の倍数の塊を切り出す。macOS の `malloc` の番地は
//! 実行のたびに変わるので、番地を当てにするプログラムは無い。塊の間隔も同じ理由で合わせない。

use sake_geom::Span;
use sake_ordered::{BTreeMap, BTreeSet};

/// 塊の番地と長さの倍数 (macOS の `malloc` の返す番地は 16 の倍数)。
pub const ALIGNMENT: u64 = 16;

/// 塊の始まりの揃え方 (2 のべき乗)。
#[derive(Clone, Copy, Debug)]
pub struct Alignment(pub u64);

/// 確保の帳簿。
#[derive(Clone, Debug, Default)]
pub struct Heap {
    /// 空いた範囲の始まりと長さ。隣り合うものは一つにする。
    free: BTreeMap<u64, u64>,
    /// 空いた範囲の (長さ, 始まり)。入る一番小さい範囲を、空きの数の対数の時間で探す。
    sizes: BTreeSet<(u64, u64)>,
    /// 渡した塊の始まりと長さ。
    used: BTreeMap<u64, u64>,
}

impl Heap {
    /// `size` バイトの頼みに渡す塊の長さ: 0 でも一つ分で、[`ALIGNMENT`] の倍数。表せなければ None。
    ///
    /// # 契約
    /// - 後: `size` 以上の、0 でない [`ALIGNMENT`] の倍数 @test(blocks_never_overlap)
    #[must_use]
    pub fn rounded(size: u64) -> Option<u64> {
        size.max(1).checked_next_multiple_of(ALIGNMENT)
    }

    /// 使える範囲を足す。始まりも長さも [`ALIGNMENT`] の倍数。帳簿のどの範囲とも重ならない。
    ///
    /// # 契約
    /// - 後: その範囲から切り出せる @test(blocks_never_overlap)
    pub fn add(&mut self, range: Span<u64>) {
        if range.len == 0 {
            return;
        }
        let Span { mut start, len: mut size } = range;
        let before = self.free.range(..start).next_back().map(|(at, length)| (*at, *length));
        if let Some((before, length)) = before.filter(|(before, length)| before.saturating_add(*length) == start) {
            self.take(before);
            start = before;
            size = size.saturating_add(length);
        }
        if let Some(length) = self.take(start.saturating_add(size)) {
            size = size.saturating_add(length);
        }
        self.put(start, size);
    }

    fn put(&mut self, start: u64, size: u64) {
        self.free.insert(start, size);
        self.sizes.insert((size, start));
    }

    /// `start` から始まる空いた範囲を外して、その長さを返す。
    fn take(&mut self, start: u64) -> Option<u64> {
        let size = self.free.remove(&start)?;
        self.sizes.remove(&(size, start));
        Some(size)
    }

    /// `size` バイトの塊を切り出す。空いた所が無ければ None。
    ///
    /// # 契約
    /// - 後: 他の塊と重ならない、[`Heap::rounded`] の長さの塊の始まり @test(blocks_never_overlap)
    pub fn allocate(&mut self, size: u64) -> Option<u64> {
        let size = Heap::rounded(size)?;
        let (length, start) = self.sizes.range((size, 0)..).next().copied()?;
        self.take(start);
        let left = length.saturating_sub(size);
        if left > 0 {
            self.put(start.saturating_add(size), left);
        }
        self.used.insert(start, size);
        Some(start)
    }

    /// `size` バイトの塊を、`alignment` (2 のべき乗) の倍数の番地から切り出す。空いた所が無ければ None。
    ///
    /// # 契約
    /// - 後: 他の塊と重ならない、`alignment` の倍数から始まる塊 @test(aligned_blocks_never_overlap)
    pub fn allocate_aligned(&mut self, size: u64, Alignment(alignment): Alignment) -> Option<u64> {
        let size = Heap::rounded(size)?;
        let (length, start, at) = self.sizes.range((size, 0)..).find_map(|&(length, start)| {
            let at = start.checked_next_multiple_of(alignment.max(ALIGNMENT))?;
            (at.checked_add(size)? <= start.checked_add(length)?).then_some((length, start, at))
        })?;
        self.take(start);
        let before = at.saturating_sub(start);
        if before > 0 {
            self.put(start, before);
        }
        let after = length.saturating_sub(before).saturating_sub(size);
        if after > 0 {
            self.put(at.saturating_add(size), after);
        }
        self.used.insert(at, size);
        Some(at)
    }

    /// 渡してある塊の長さ。塊の始まりでなければ None。
    ///
    /// # 契約
    /// - 後: [`Heap::allocate`] が切り出した長さ @test(blocks_never_overlap)
    #[must_use]
    pub fn size_of(&self, at: u64) -> Option<u64> {
        self.used.get(&at).copied()
    }

    /// 塊を返す。塊の始まりでなければ false。
    ///
    /// # 契約
    /// - 後: 返した範囲は再び切り出せる @test(blocks_never_overlap)
    pub fn release(&mut self, at: u64) -> bool {
        let Some(size) = self.used.remove(&at) else { return false };
        self.add(Span { start: at, len: size });
        true
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
