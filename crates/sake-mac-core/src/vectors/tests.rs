use proptest::prelude::*;
use sake_geom::Span;

use super::{Buffers, entries};

proptest! {
    #[test]
    fn the_count_is_one_to_1024(count in prop_oneof![-3_i32..1030, any::<i32>()]) {
        let expected = (1..=1024).contains(&count).then(|| usize::try_from(count).unwrap_or(0));
        prop_assert_eq!(entries(count), expected);
    }

    #[test]
    fn entries_are_read_in_order(rows in prop::collection::vec((any::<u64>(), 0_u64..1 << 40), 0..8), extra in 0_usize..16) {
        let mut bytes: Vec<u8> = rows.iter().flat_map(|&(start, len)| [start.to_le_bytes(), len.to_le_bytes()].concat()).collect();
        let read = Buffers::read(&bytes);
        let expected: Vec<Span<u64>> = rows.iter().map(|&(start, len)| Span { start, len }).collect();
        prop_assert_eq!(read.as_ref().map(Buffers::spans), Some(expected.as_slice()));
        prop_assert_eq!(read.map(|read| read.total()), Some(rows.iter().map(|row| row.1).sum()));
        bytes.extend(core::iter::repeat_n(0, extra));
        prop_assert_eq!(Buffers::read(&bytes).is_none(), extra != 0);
    }

    /// 一バイトずつ順に配る素朴な数え方と比べる。
    #[test]
    fn pieces_cover_the_bytes_in_order(spans in prop::collection::vec((0_u64..1000, 0_u64..6), 0..6), len in 0_usize..24) {
        let bytes = spans.iter().flat_map(|&(start, size)| [start.to_le_bytes(), size.to_le_bytes()].concat()).collect::<Vec<_>>();
        let buffers = Buffers::read(&bytes).ok_or_else(|| TestCaseError::fail("rows"))?;
        let mut slow = Vec::new();
        for &(start, size) in &spans {
            for offset in 0..size {
                if slow.len() < len {
                    slow.push(start.wrapping_add(offset));
                }
            }
        }
        let mut made = Vec::new();
        for (at, range) in buffers.pieces(len) {
            prop_assert_eq!(range.start, made.len());
            made.extend((0_u64..).take(range.len()).map(|offset| at.wrapping_add(offset)));
        }
        prop_assert_eq!(made, slow);
    }
}

#[test]
fn a_length_sum_beyond_64_bits_is_refused() {
    let bytes = [[0; 8], 1_u64.to_le_bytes(), [0; 8], u64::MAX.to_le_bytes()].concat();
    assert_eq!(Buffers::read(&bytes), None);
}
