//! ヒープの覚えの試験: 8 バイトの単位の一つずつに持ち主を書いた地図に、乱数で作った呼び出しの列を同じ順に当てる。

use sake_geom::Span;
use super::{Align, Block, Growth, Heap, Tail};
use super::walk::{Kind, Step, walk};
use proptest::prelude::*;

/// 地図の一マスのバイト数。
const UNIT: u32 = 8;
/// 一つの領域のマスの数。
const CELLS: usize = 16;
/// 隣り合う二つの領域 (つながないことを確かめる) と、離れた一つの先頭。
const REGIONS: [u32; 3] = [0x1000, 0x1080, 0x2000];

/// 並べた呼び出し。
#[derive(Clone, Copy, Debug)]
enum Op {
    Take(u32),
    Free(usize, u32),
    Resize(usize, u32),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0u32..80).prop_map(Op::Take),
        2 => (0usize..8, prop_oneof![4 => Just(0u32), 1 => Just(UNIT)]).prop_map(|(which, off)| Op::Free(which, off)),
        3 => (0usize..8, 0u32..100).prop_map(|(which, size)| Op::Resize(which, size)),
    ]
}

/// 模型: 領域ごとの、マスの持ち主 (ブロックの先頭の番地)。
struct Map {
    cells: Vec<[Option<u32>; CELLS]>,
    /// ブロックの先頭と頼んだ大きさ (取った順)。
    blocks: Vec<(u32, u32)>,
}

/// `size` バイトの要求に要るマスの数。
fn needed(size: u32) -> usize {
    usize::try_from(size.max(1).div_ceil(UNIT)).unwrap_or(usize::MAX)
}

fn address(region: usize, cell: usize) -> u32 {
    let base = REGIONS.get(region).copied().unwrap_or(0);
    base.saturating_add(u32::try_from(cell).unwrap_or(0).saturating_mul(UNIT))
}

impl Map {
    /// ブロック `start` の領域と、先頭のマスと、マスの数。
    fn place(&self, start: u32) -> Option<(usize, usize, usize)> {
        self.cells.iter().enumerate().find_map(|(region, cells)| {
            let first = cells.iter().position(|cell| *cell == Some(start))?;
            Some((region, first, cells.iter().filter(|cell| **cell == Some(start)).count()))
        })
    }

    fn fill(&mut self, region: usize, first: usize, count: usize, value: Option<u32>) {
        if let Some(cells) = self.cells.get_mut(region) {
            cells.iter_mut().skip(first).take(count).for_each(|cell| *cell = value);
        }
    }

    /// `first` から続く空いたマスの数。
    fn run(&self, region: usize, first: usize) -> usize {
        self.cells.get(region).map_or(0, |cells| cells.iter().skip(first).take_while(|cell| cell.is_none()).count())
    }

    /// 最も低い、`count` マス空いている場所 (番地の順)。
    fn lowest(&self, count: usize) -> Option<(usize, usize)> {
        (0..REGIONS.len()).flat_map(|region| (0..CELLS).map(move |cell| (region, cell))).find(|&(region, cell)| self.run(region, cell) >= count)
    }

    fn longest(&self) -> u32 {
        let cells = (0..REGIONS.len()).flat_map(|region| (0..CELLS).map(move |cell| (region, cell))).map(|(region, cell)| self.run(region, cell)).max();
        u32::try_from(cells.unwrap_or(0)).unwrap_or(u32::MAX).saturating_mul(UNIT)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn calls_match_the_byte_map(ops in prop::collection::vec(op(), 0..48), rest in 0u32..200) {
        let mut heap = Heap::default();
        let mut map = Map { cells: vec![[None; CELLS]; REGIONS.len()], blocks: Vec::new() };
        for start in REGIONS {
            heap.add_region(Span { start, len: 0x80 });
        }
        for op in ops {
            match op {
                Op::Take(size) => {
                    let count = needed(size);
                    let place = map.lowest(count);
                    let taken = heap.take(Block::new(size, Align::Eight).unwrap());
                    prop_assert_eq!(taken, place.map(|(region, cell)| address(region, cell)));
                    if let (Some((region, cell)), Some(start)) = (place, taken) {
                        map.fill(region, cell, count, Some(start));
                        map.blocks.push((start, size));
                    }
                }
                Op::Free(which, off) => {
                    let start = map.blocks.get(which).map_or(0x3000, |block| block.0).saturating_add(off);
                    let found = map.blocks.iter().position(|block| block.0 == start);
                    prop_assert_eq!(heap.free(start), found.is_some());
                    if let (Some(index), Some((region, first, count))) = (found, map.place(start)) {
                        map.fill(region, first, count, None);
                        map.blocks.remove(index);
                    }
                }
                Op::Resize(which, size) => {
                    let start = map.blocks.get(which).map_or(0x3000, |block| block.0);
                    let block = Block::new(size, Align::Eight).unwrap();
                    let expected = map.place(start).map(|(region, first, have)| {
                        let want = needed(size);
                        let after = first.saturating_add(have);
                        let fits = want <= have || map.run(region, after) >= want.saturating_sub(have);
                        if fits {
                            map.fill(region, first, have, None);
                            map.fill(region, first, want, Some(start));
                        }
                        fits
                    });
                    prop_assert_eq!(heap.resize_in_place(start, block), expected);
                    if expected == Some(true)
                        && let Some(row) = map.blocks.iter_mut().find(|row| row.0 == start)
                    {
                        row.1 = size;
                    }
                }
            }
            for &(start, size) in &map.blocks {
                prop_assert_eq!(heap.block(start).map(Block::size), Some(size));
            }
            prop_assert_eq!(heap.longest_free(0), map.longest());
            prop_assert_eq!(heap.longest_free(rest), map.longest().max(rest));
        }
    }

    #[test]
    fn capacities_match_wide_arithmetic(size in prop_oneof![0u32..40, u32::MAX - 40..=u32::MAX, any::<u32>()], wide: bool) {
        let align = if wide { Align::Sixteen } else { Align::Eight };
        let unit = u64::from(align.bytes());
        let expected = u64::from(size.max(1)).div_ceil(unit).saturating_mul(unit);
        let block = Block::new(size, align);
        prop_assert_eq!(block.map(|block| u64::from(block.capacity())), u32::try_from(expected).is_ok().then_some(expected));
        prop_assert!(block.is_none_or(|block| block.size() == size));
    }

    #[test]
    fn walking_visits_every_byte_once(sizes in prop::collection::vec(0u32..40, 0..12), freed in prop::collection::vec(any::<bool>(), 12)) {
        let mut heap = Heap::default();
        for start in REGIONS {
            heap.add_region(Span { start, len: 0x80 });
        }
        let taken: Vec<_> = sizes.iter().filter_map(|&size| heap.take(Block::new(size, Align::Eight)?)).collect();
        for (&start, &free) in taken.iter().zip(&freed) {
            if free {
                prop_assert!(heap.free(start));
            }
        }
        let areas = heap.areas();
        let mut previous = None;
        let mut covered = Vec::new();
        let mut regions = 0;
        while let Step::Next(entry) = walk(&heap, &areas, previous) {
            match entry.kind {
                Kind::Region => {
                    regions = usize::saturating_add(regions, 1);
                    covered.push(entry.at);
                }
                Kind::Busy => {
                    let block = heap.block(entry.at);
                    prop_assert_eq!(block.map(Block::size), Some(entry.size));
                    covered.push(entry.at.saturating_add(block.map_or(0, Block::capacity)));
                }
                Kind::Free => covered.push(entry.at.saturating_add(entry.size)),
                Kind::Uncommitted => prop_assert!(false, "足した領域は全て確定している"),
            }
            previous = Some((entry.at, entry.kind));
        }
        prop_assert_eq!(walk(&heap, &areas, previous), Step::Done);
        prop_assert_eq!(regions, REGIONS.len());
        prop_assert!(covered.windows(2).all(|pair| pair[0] <= pair[1]));
        let inside = REGIONS[0].saturating_add(1);
        prop_assert_eq!(walk(&heap, &areas, Some((inside, Kind::Region))), Step::Stale);
    }
}

proptest! {
    #[test]
    fn growth_fits_the_reservation(committed in 0u32..0x1000_0000, room in 0u32..0x10_0000, capacity in 0u32..0x10_0000, align in 8u32..=16) {
        let growth = Growth { end: committed.saturating_add(room), committed, capacity, align, page: 0x1000 };
        let need = u64::from(capacity).saturating_add(u64::from(align));
        let len = need.div_ceil(0x1000).saturating_mul(0x1000);
        prop_assert_eq!(growth.len().map(u64::from), (len <= u64::from(room)).then_some(len));
        prop_assert_eq!(growth.is_empty(), growth.len().is_none_or(|len| len == 0));
        if let Some(len) = growth.len() {
            prop_assert!(growth.after(len) <= growth.end && growth.after(len).saturating_sub(committed) == len);
        }
    }

    #[test]
    fn the_tail_starts_after_the_old_bytes(target in 0u32..0x1000_0000, old in 0u32..0x10_0000, size in 0u32..0x10_0000) {
        let tail = Tail { target, old, size }.zeroed();
        prop_assert_eq!(tail.start.saturating_sub(target), old);
        prop_assert_eq!(tail.len, size.saturating_sub(old));
    }
}
