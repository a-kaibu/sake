//! 合成の表の試験。期待する値は Windows 実機 (guest/dwcluster.golden) の出力の規則。

use proptest::prelude::*;

use super::{Pair, composed, made_of};

/// 記号は書いた順に合成し、異体字の選択は飛ばす。一つでも合成できない記号や、仮名は合成しない。
#[test]
fn marks_are_composed_in_order() {
    let rows: [(&[u32], Option<u32>); 9] = [
        (&[0x65, 0x301], Some(0xE9)),
        (&[0x75, 0x308, 0x301], Some(0x1D8)),
        (&[0x75, 0x301, 0x308], None),
        (&[0x65, 0xFE00, 0x301], Some(0xE9)),
        (&[0x65, 0x200D, 0x301], None),
        (&[0x65, 0xFE00], None),
        (&[0x304B, 0x3099], None),
        (&[0xA8, 0x301], None),
        (&[], None),
    ];
    for (points, made) in rows {
        assert_eq!(composed(points), made, "{points:x?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 二分探索の引き方は、頭から順に探すのと同じ。
    #[test]
    fn made_of_is_a_plain_search(rows in prop::collection::btree_map((0u16..6, 0u16..6), 0u16..100, 0..8), base in 0u32..7, mark in 0u32..7) {
        let bytes: Vec<[u8; 6]> = rows.iter().map(|((first, second), made)| {
            let ([a, b], [c, d], [e, f]) = (first.to_le_bytes(), second.to_le_bytes(), made.to_le_bytes());
            [a, b, c, d, e, f]
        }).collect();
        let held = rows.iter().find(|((first, second), _)| u32::from(*first) == base && u32::from(*second) == mark).map(|(_, made)| u32::from(*made));
        prop_assert_eq!(made_of(&bytes, Pair { base, mark }), held);
    }

    #[test]
    fn a_letter_without_marks_is_not_composed(point: u32) {
        prop_assert_eq!(composed(&[point]), None);
    }
}
