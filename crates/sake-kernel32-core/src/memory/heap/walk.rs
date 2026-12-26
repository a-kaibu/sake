//! HeapWalk の項目の並び: 領域ごとに、領域・ブロックと空いた範囲 (番地の順)・確定していない範囲 (guest/heaplock.golden)。

use sake_num::{Absent, OrAbsent as _};

use super::Heap;

/// 歩く一つの領域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// 領域の先頭。
    pub base: u32,
    /// 先頭の、ブロックに使わない見出しの長さ。
    pub header: u32,
    /// 確定した範囲の終わり。
    pub committed: u32,
    /// 予約の終わり。
    pub end: u32,
}

/// 項目の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 領域。
    Region,
    /// 使っているブロック。
    Busy,
    /// 空いた範囲。
    Free,
    /// 予約して確定していない範囲。
    Uncommitted,
}

/// 一つの項目。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// 項目の先頭 (lpData)。
    pub at: u32,
    /// 種類。
    pub kind: Kind,
    /// 長さ (cbData): 使っているブロックは頼まれた大きさ、領域は見出しの長さ。
    pub size: u32,
    /// 使っているブロックの、容量のうち頼まれていない長さ (cbOverhead)。
    pub overhead: u32,
    /// 領域の番号 (iRegionIndex)。
    pub region: u8,
}

/// 次の項目を探した結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// 次の項目。
    Next(Entry),
    /// 次が無い。
    Done,
    /// 前の項目がヒープに無い。
    Stale,
}

impl Heap {
    /// 足した領域を歩く形で、番地の順に。見出しは無く、全てが確定している。
    ///
    /// # 契約
    /// - 後: 足した領域ごとに、先頭から中のブロックと空いた範囲の終わりまで @test(walking_visits_every_byte_once)
    #[must_use]
    pub fn areas(&self) -> Vec<Area> {
        let mut areas = Vec::new();
        let mut bases = Vec::new();
        for &base in &self.regions {
            bases.push(base);
        }
        for (index, &base) in bases.iter().enumerate() {
            let until = match bases.get(index.saturating_add(1)) {
                Some(&next) => next,
                None => u32::MAX,
            };
            let mut end = base;
            for (&start, &len) in self.free.range(base..until) {
                end = end.max(start.saturating_add(len));
            }
            for (&start, block) in self.used.range(base..until) {
                end = end.max(start.saturating_add(block.capacity.0));
            }
            areas.push(Area { base, header: 0, committed: end, end });
        }
        areas
    }

    /// `from` 以上 `end` 未満から始まる、番地の一番低いブロックか空いた範囲。
    fn entry_from(&self, from: u32, end: u32, region: u8) -> Option<Entry> {
        if from >= end {
            return None;
        }
        let busy = self.used.range(from..end).next().map(|(&at, block)| Entry { at, kind: Kind::Busy, size: block.size.0, overhead: block.capacity.0.saturating_sub(block.size.0), region });
        let free = self.free.range(from..end).next().map(|(&at, &len)| Entry { at, kind: Kind::Free, size: len, overhead: 0, region });
        match (busy, free) {
            (Some(busy), Some(free)) => Some(if busy.at < free.at { busy } else { free }),
            (busy, free) => busy.or(free),
        }
    }
}

/// 領域の並び `areas` のヒープ `heap` で、前の項目 `previous` (先頭と種類) の次の項目。`None` は初めから。
///
/// # 契約
/// - 後: 前の項目が無ければ初めの領域。領域の次は中の最初のブロックか空いた範囲、その次は番地の順、最後に確定していない範囲、次の領域。
///   前の項目がヒープに無ければ `Stale` @test(walking_visits_every_byte_once)
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[must_use]
pub fn walk(heap: &Heap, areas: &[Area], previous: Option<(u32, Kind)>) -> Step {
    let region = |index: usize| match areas.get(index).zip(u8::try_from(index).ok()) {
        Some((area, number)) => Step::Next(Entry { at: area.base, kind: Kind::Region, size: area.header, overhead: 0, region: number }),
        None => Step::Done,
    };
    let Some((at, kind)) = previous else { return region(0) };
    let found = areas.iter().enumerate().find(|(_, area)| match kind {
        Kind::Region => area.base == at,
        Kind::Uncommitted => area.committed == at,
        Kind::Busy | Kind::Free => area.base <= at && at < area.committed,
    });
    let Some((index, area)) = found else { return Step::Stale };
    let Some(number) = u8::try_from(index).ok() else { return Step::Stale };
    let from = match kind {
        Kind::Region => area.base.saturating_add(area.header),
        Kind::Uncommitted => return region(index.saturating_add(1)),
        Kind::Busy | Kind::Free => {
            let exists = if kind == Kind::Busy { heap.used.contains_key(&at) } else { heap.free.contains_key(&at) };
            if !exists {
                return Step::Stale;
            }
            at.saturating_add(1)
        }
    };
    if let Some(entry) = heap.entry_from(from, area.committed, number) {
        return Step::Next(entry);
    }
    if area.committed < area.end {
        return Step::Next(Entry { at: area.committed, kind: Kind::Uncommitted, size: area.end.saturating_sub(area.committed), overhead: 0, region: number });
    }
    region(index.saturating_add(1))
}
