use proptest::prelude::*;

use super::{ALIGNMENT, Alignment, Heap, Span};

#[derive(Clone, Copy, Debug)]
enum Op {
    Allocate(u64),
    /// 渡した塊の何番目かを返す。
    Release(usize),
    /// 塊の始まりでない番地を返す。
    Stray(u64),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![4 => (0..600_u64).prop_map(Op::Allocate), 3 => any::<usize>().prop_map(Op::Release), 1 => (0..5000_u64).prop_map(Op::Stray)]
}

#[test]
fn neighbours_become_one() {
    let mut heap = Heap::default();
    heap.add(Span { start: 0x1000, len: 0x20 });
    heap.add(Span { start: 0x1040, len: 0x20 });
    heap.add(Span { start: 0x1020, len: 0x20 });
    heap.add(Span { start: 0x2000, len: 0 });
    assert_eq!(heap.allocate(0x60), Some(0x1000));
    assert_eq!(heap.allocate(1), None);
    assert_eq!(heap.allocate(u64::MAX), None);
    assert_eq!(Heap::rounded(0), Some(ALIGNMENT));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn blocks_never_overlap(ops in prop::collection::vec(op(), 0..80)) {
        const START: u64 = 0x1_0000;
        const SIZE: u64 = 0x1000;
        let mut heap = Heap::default();
        heap.add(Span { start: START, len: SIZE });
        let mut blocks: Vec<(u64, u64)> = Vec::new();
        for op in ops {
            match op {
                Op::Allocate(size) => {
                    let rounded = size.max(1).div_ceil(ALIGNMENT).saturating_mul(ALIGNMENT);
                    // 素直に並べた空きの中の、入る一番小さく低いもの
                    let mut sorted = blocks.clone();
                    sorted.sort_unstable();
                    sorted.push((START.saturating_add(SIZE), 0));
                    let mut from = START;
                    let mut gaps = Vec::new();
                    for (start, length) in sorted {
                        gaps.push((start.saturating_sub(from), from));
                        from = start.saturating_add(length);
                    }
                    let best = gaps.into_iter().filter(|(gap, _)| *gap >= rounded).min();
                    prop_assert_eq!(heap.allocate(size), best.map(|(_, at)| at));
                    if let Some((_, at)) = best {
                        prop_assert_eq!(heap.size_of(at), Some(rounded));
                        blocks.push((at, rounded));
                    }
                }
                Op::Release(pick) => {
                    if !blocks.is_empty() {
                        let (at, _) = blocks.swap_remove(pick.checked_rem(blocks.len()).unwrap_or(0));
                        prop_assert!(heap.release(at));
                        prop_assert!(!heap.release(at));
                        prop_assert_eq!(heap.size_of(at), None);
                    }
                }
                Op::Stray(at) => {
                    let at = START.saturating_add(at);
                    if blocks.iter().all(|(start, _)| *start != at) {
                        prop_assert!(!heap.release(at));
                    }
                }
            }
        }
        // 全て返せば、全体が一つに戻る
        for (at, _) in blocks {
            prop_assert!(heap.release(at));
        }
        prop_assert_eq!(heap.allocate(SIZE), Some(START));
    }
}

proptest! {
    #[test]
    fn aligned_blocks_never_overlap(requests in proptest::collection::vec((0u64..600, 0u32..10), 1..40)) {
        let mut heap = Heap::default();
        heap.add(Span { start: 0x1000, len: 0x10000 });
        let mut taken: Vec<(u64, u64)> = Vec::new();
        for (size, shift) in requests {
            let alignment = 1u64 << shift;
            let Some(at) = heap.allocate_aligned(size, Alignment(alignment)) else { continue };
            prop_assert!(at.is_multiple_of(alignment));
            let end = at.wrapping_add(size.max(1));
            prop_assert!(at >= 0x1000 && end <= 0x11000);
            prop_assert!(taken.iter().all(|&(from, to)| end <= from || at >= to));
            taken.push((at, end));
        }
        for (at, _) in taken {
            prop_assert!(heap.release(at));
        }
        prop_assert_eq!(heap.allocate(0x10000), Some(0x1000));
    }
}
