use proptest::prelude::*;

use super::*;
use crate::fonts::Look;
use crate::wrap::Cluster;

const RISE: Rise = Rise { ascent: 14.0, descent: 2.0 };

/// 幅 `widths` の単位が左から並ぶ一行の地図。
fn row_of(widths: &[u8]) -> Map {
    let mut left = 0.0;
    let units = widths
        .iter()
        .zip(0_u32..)
        .map(|(width, position)| {
            let unit = Unit { position, length: 1, left, width: f32::from(*width), rise: RISE, level: 0, kind: Kind::Text };
            left += unit.width;
            unit
        })
        .collect();
    let total = u32::try_from(widths.len()).unwrap();
    Map { rows: vec![Row { top: 0.0, height: 16.0, baseline: 14.0, left: 0.0, units, hidden: false }], total, level: 0, empty: RISE }
}

/// 幅 `width` で、空白 `space` の後で折り返せるまとまり。
fn piece(width: u8, space: bool) -> Piece {
    let role = if space { Role::Space } else { Role::Plain };
    let cluster = Cluster { width: f32::from(width), length: 1, role, wraps: space, forced: false };
    Piece { cluster, rise: RISE, size: 16.0, look: Look { row: crate::fonts::WESTERN.shapes[0].fonts[0], added: 0 }, shift: 0.0, point: 0x61, drawn: Vec::new(), object: 0, paired: false, stood: false }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_position_is_answered_by_its_unit(widths in proptest::collection::vec(1_u8..40, 1..12), at in 0_u32..16, trailing in any::<bool>()) {
        let map = row_of(&widths);
        let ([x, y], found) = position(&map, at, trailing);
        prop_assert_eq!(found.words()[0], at.min(map.total));
        prop_assert_eq!(y, 0.0);
        let width: f32 = widths.iter().map(|width| f32::from(*width)).sum();
        prop_assert!(x >= 0.0 && x <= width);
        prop_assert_eq!(found.length, u32::from(at < map.total));
    }

    #[test]
    fn a_point_is_answered_by_a_unit_of_its_row(widths in proptest::collection::vec(1_u8..40, 1..12), x in -50.0_f32..500.0, y in -20.0_f32..40.0) {
        let map = row_of(&widths);
        let hit = point(&map, [x, y]);
        prop_assert!(hit.found.position < map.total);
        prop_assert_eq!(hit.inside, x >= hit.found.left && x <= hit.found.left + hit.found.width && (0.0..=16.0).contains(&y));
        prop_assert_eq!(hit.trailing, x >= hit.found.left + hit.found.width / 2.0);
    }

    #[test]
    fn a_range_is_split_and_floored(widths in proptest::collection::vec(1_u8..40, 1..12), from in 0_u32..16, length in 0_u32..16) {
        let map = row_of(&widths);
        let found = ranged(&map, from..from.saturating_add(length));
        prop_assert_eq!(found.len(), 1);
        let start = from.min(map.total);
        prop_assert_eq!(found[0].position, start);
        prop_assert_eq!(found[0].length, from.saturating_add(length).min(map.total).saturating_sub(start));
    }

    #[test]
    fn the_narrowest_width_is_the_widest_word(words in proptest::collection::vec(proptest::collection::vec(1_u8..40, 1..6), 1..6)) {
        let pieces: Vec<Piece> = words.iter().flat_map(|word| word.iter().map(|width| piece(*width, false)).chain([piece(9, true)])).collect();
        let widest = words.iter().map(|word| word.iter().map(|width| f32::from(*width)).sum::<f32>()).fold(0.0, f32::max);
        prop_assert_eq!(narrowest(&pieces), widest);
    }

    #[test]
    fn units_follow_one_another(widths in proptest::collection::vec(1_u8..40, 1..12)) {
        let pieces: Vec<Piece> = widths.iter().map(|width| piece(*width, false)).collect();
        let clusters = pieces.len();
        let whole: f32 = widths.iter().map(|width| f32::from(*width)).sum();
        let line = crate::wrap::Line { clusters, length: u32::try_from(clusters).unwrap(), trailing: 0, newline: 0, width: whole, whole };
        let row = crate::place::Row { height: 16.0, baseline: 14.0, before: 0.0, after: 0.0, shown: true };
        let across = crate::place::Across { left: 0.0, width: whole, whole };
        let placed = Placed { line, row, across, trimmed: false, kept: crate::trim::Kept { head: clusters, tail: clusters }, sign: None };
        let composed = Composed { pieces, lines: vec![placed], empty: RISE, top: 0.0, turned: Vec::new() };
        let map = mapped(&composed, None, 0);
        prop_assert_eq!(map.total, u32::try_from(clusters).unwrap());
        let lefts: Vec<f32> = map.rows[0].units.iter().map(|unit| unit.left).collect();
        let mut across = 0.0;
        for (left, width) in lefts.iter().zip(&widths) {
            prop_assert_eq!(*left, across);
            across += f32::from(*width);
        }
    }
}
