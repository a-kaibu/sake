use proptest::prelude::*;

use super::*;

fn point(x: i16, y: i16) -> Point {
    Point { x: Real::from_int(i32::from(x)), y: Real::from_int(i32::from(y)) }
}

proptest! {
    #[test]
    fn a_glyph_is_closed_figures_ending_in_a_marker(points in proptest::collection::vec(proptest::collection::vec((any::<i16>(), any::<i16>(), any::<bool>()), 1..8), 1..4), size in 1u16..512) {
        let contours: Vec<Vec<Corner>> = points.iter().map(|contour| contour.iter().map(|&(x, y, on)| Corner { at: point(x, y), on }).collect()).collect();
        let stand = Stand { origin: point(0, 0), pen: point(1, 2), scale: Real::from_int(i32::from(size)), per: Real::ONE / Real::from_int(i32::from(size)) };
        let loose = contours.iter().any(|contour| contour.first().is_some_and(|corner| !corner.on) && contour.last().is_some_and(|corner| !corner.on));
        let found = glyph(&contours, stand);
        prop_assert_eq!(found.is_none(), loose);
        if let Some(nodes) = found {
            let figures = nodes.iter().filter(|node| node.kind & 0x7 == START).count();
            prop_assert_eq!(figures, contours.len());
            prop_assert_eq!(nodes.iter().filter(|node| node.kind & CLOSE != 0).count(), contours.len());
            prop_assert_eq!(nodes.iter().filter(|node| node.kind & MARKER != 0).count(), 1);
        }
    }

    #[test]
    fn only_a_kern_feature_kerns(tags in proptest::collection::vec(prop_oneof![Just(*b"kern"), Just(*b"vpal"), any::<[u8; 4]>()], 0..6)) {
        let mut gpos = vec![0, 1, 0, 0, 0, 0, 0, 8];
        gpos.extend(u16::try_from(tags.len()).unwrap().to_be_bytes());
        for tag in &tags {
            gpos.extend(tag);
            gpos.extend([0, 0]);
        }
        prop_assert_eq!(kerns(&gpos), tags.contains(b"kern"));
        prop_assert!(kerns(&gpos[..7]));
    }

    #[test]
    fn letters_are_spread_unless_typographic(width in any::<u16>(), em in 1u16..=16384) {
        let plain = Spread { em, typographic: true }.advance(width);
        prop_assert!(plain.equals(Real::from_int(i32::from(width))));
        let spread = Spread { em, typographic: false }.advance(width) + Real::from_int(8);
        prop_assert!(plain.at_most(spread));
    }

    #[test]
    fn the_shift_stays_inside_the_spare(given in -20000i32..20000, used in -20000i32..20000) {
        let room = Room { given: Real::from_int(given), used: Real::from_int(used) };
        let spare = given.saturating_sub(used);
        prop_assert!(room.shift(0).is_zero());
        prop_assert_eq!(Room::of(Real::from_int(given), UNITS, Real::from_int(used)), room);
        prop_assert!(room.shift(1).equals(Real::from_int(spare / 2)));
        prop_assert!(room.shift(2).equals(Real::from_int(spare)));
    }

    #[test]
    fn the_padding_is_about_a_sixth(em in 1u16..=16384, unit in any::<u16>()) {
        let sixth = Real::from_int(i32::from(em)) / Real::from_int(6);
        prop_assert!(padding(em).at_most(sixth));
        prop_assert!(plain(unit) <= (unit >= 0x20));
    }
}
