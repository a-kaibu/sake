//! 流れの見出しと部分の順の性質。

use super::{Bits, CHUNK, Kind, MAGIC, Opening, Part, Progress, Strip, Unread, VERSION, after, chunk, opening};
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

/// 見出しの 28 バイト。
fn head(count: u16, capacity: u16, size: [u16; 2], background: u32, flags: u16) -> Vec<u8> {
    let mut bytes = Vec::new();
    for half in [u16::try_from(MAGIC).unwrap(), u16::try_from(VERSION).unwrap(), count, capacity, 0, size[0], size[1]] {
        bytes.extend(half.to_le_bytes());
    }
    bytes.extend(background.to_le_bytes());
    bytes.extend(flags.to_le_bytes());
    bytes.resize(28, 0);
    bytes
}

#[test]
fn every_kind_reads_its_parts_once() {
    for (kind, strips, tail) in [(Kind::Device, 2, true), (Kind::SectionMasked, 2, false), (Kind::Section, 1, false)] {
        for indexed in [false, true] {
            let parts: Vec<Part> = std::iter::successors(Some(Part::Head), |&part| after(part, kind, indexed)).collect();
            let pixels = parts.iter().filter(|part| matches!(part, Part::Bits(_))).count();
            assert_eq!(pixels, strips);
            assert_eq!(parts.contains(&Part::Table(Strip::Color)), indexed);
            assert_eq!(parts.last() == Some(&Part::Tail), tail);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn measured_headers_keep_their_fields(count: u16, capacity in 1u16.., width in 1u16.., height in 1u16.., background: u32, pick in 0usize..3) {
        let flags = [0x10FFu16, 0x21, 0x20][pick];
        let Opening::Head(read) = opening(&head(count, capacity, [width, height], background, flags)) else {
            return Err(proptest::test_runner::TestCaseError::fail("測った見出しを読まない"));
        };
        prop_assert_eq!((read.count, read.capacity, read.background), (u32::from(count), u32::from(capacity), background));
        prop_assert_eq!(read.size, [u32::from(width), u32::from(height)]);
    }

    #[test]
    fn short_or_foreign_headers_are_never_accepted(bytes in proptest::collection::vec(any::<u8>(), 0..40)) {
        if bytes.first() != Some(&b'I') || bytes.get(1) != Some(&b'L') {
            prop_assert_eq!(opening(&bytes), Opening::Refused);
        }
    }

    #[test]
    fn chunks_add_up_to_the_pixels(row in 1u32..=CHUNK, rows in 0u32..2000) {
        let mut left = row.saturating_mul(rows);
        while left > 0 {
            let bytes = chunk(Unread { row, left }).unwrap();
            prop_assert!(bytes > 0 && bytes <= CHUNK && bytes.checked_rem(row) == Some(0));
            left = left.saturating_sub(bytes);
        }
    }

    #[test]
    fn headers_of_empty_lists_are_unmeasured(capacity in 0u16..3, width in 0u16..3, height in 0u16..3) {
        let read = opening(&head(1, capacity, [width, height], 0, 0x21));
        prop_assert_eq!(read == Opening::Unmeasured, capacity == 0 || width == 0 || height == 0);
    }

    /// 読んだ並びの書く印は、読むときの印の下の 8 ビットと同じ色とマスクを指す。
    #[test]
    fn read_lists_write_their_flags(at in 0..3_usize) {
        let kind = [Kind::Device, Kind::SectionMasked, Kind::Section][at];
        let flags = kind.written_flags();
        prop_assert_eq!(flags & 1 == 1, kind != Kind::Section);
        prop_assert_eq!(flags & 0xFE == 0xFE, kind == Kind::Device);
    }

    #[test]
    fn a_row_is_the_share_of_one_line(row in 0u32..10_000, rows in 0u32..10_000) {
        let len = row.saturating_mul(rows);
        let got = Bits { len, rows }.row();
        prop_assert_eq!(got, if rows == 0 { 0 } else { row });
    }

    #[test]
    fn reading_lowers_what_is_left(left: u32, got: u32) {
        let rest = Progress { left, got }.remaining();
        prop_assert_eq!(u64::from(rest), u64::from(left.max(got).saturating_sub(got)));
    }
}
