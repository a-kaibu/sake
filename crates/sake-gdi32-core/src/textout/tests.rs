//! TextOut の判断の性質。

use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_ordered::{BTreeMap, BTreeSet};

use super::*;

fn coordinate() -> impl Strategy<Value = i64> {
    -1000i64..1000
}

fn point() -> impl Strategy<Value = Point<i64>> {
    (coordinate(), coordinate()).prop_map(|(x, y)| Point { x, y })
}

fn corners() -> impl Strategy<Value = Corners> {
    any::<[u32; 4]>().prop_map(|[x0, y0, x1, y1]| Corners { x0, y0, x1, y1 })
}

fn area() -> impl Strategy<Value = Area> {
    corners().prop_map(rectangle)
}

fn position() -> impl Strategy<Value = Point<i32>> {
    any::<[i32; 2]>().prop_map(|[x, y]| Point { x, y })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn only_printable_ascii_becomes_codes(bytes in proptest::collection::vec(any::<u8>(), 0..8)) {
        let printable = bytes.iter().all(|byte| (b' '..=b'~').contains(byte));
        prop_assert_eq!(ascii_codes(&bytes), printable.then(|| bytes.iter().map(|&byte| u32::from(byte)).collect::<Vec<_>>()));
    }

    #[test]
    fn control_and_surrogate_units_are_refused(unit in any::<u16>()) {
        match unit_code(unit) {
            Ok(code) => prop_assert!(code >= 0x20 && code != 0x7F && char::from_u32(code).is_some()),
            Err(UnitRefusal::Control) => prop_assert!(unit < 0x20 || unit == 0x7F),
            Err(UnitRefusal::Surrogate) => prop_assert!(char::from_u32(u32::from(unit)).is_none()),
        }
    }

    #[test]
    fn the_current_position_is_used_only_when_asked(align in any::<u32>(), current in position(), at in point()) {
        let from = origin(align, current, at);
        if updates_position(align) {
            prop_assert_eq!((from.x, from.y), (i64::from(current.x), i64::from(current.y)));
        } else {
            prop_assert_eq!(from, at);
        }
    }

    #[test]
    fn the_position_follows_the_horizontal_alignment(align in any::<u32>(), start in point(), width in coordinate(), height in coordinate(), current in position()) {
        let moved = advanced(align, start, Size { width, height }, current).expect("小さい位置");
        let (x, y) = (i64::from(moved.x), i64::from(moved.y));
        let want = match align & 6 {
            0 => start.x.saturating_add(width),
            2 => start.x,
            _ => i64::from(current.x),
        };
        prop_assert_eq!((x, y), (want, start.y.saturating_add(height)));
        prop_assert_eq!(advanced(0, Point { x: i64::from(i32::MAX), y: 0 }, Size { width: 1, height: 0 }, current), None);
    }

    #[test]
    fn only_a_translation_has_an_offset(from in point(), right in -3i64..4, down in -3i64..4) {
        let to = Point { x: from.x.saturating_add(right), y: from.y.saturating_add(down) };
        prop_assert_eq!(unit_offset(Mapped { from, to }), (right == 1 && down == 1).then_some(from));
    }

    #[test]
    fn shifting_back_restores_the_area(area in area(), by in point()) {
        let back = Point { x: by.x.saturating_neg(), y: by.y.saturating_neg() };
        let restored = shifted(shifted(area, by), back);
        prop_assert_eq!((restored.left, restored.top, restored.right, restored.bottom), (area.left, area.top, area.right, area.bottom));
    }

    #[test]
    fn the_corners_come_out_ordered(words in corners()) {
        let area = rectangle(words);
        let [x0, y0, x1, y1] = [words.x0, words.y0, words.x1, words.y1].map(|word| i64::from(word.cast_signed()));
        prop_assert!(area.left <= area.right && area.top <= area.bottom);
        prop_assert!([x0, x1].contains(&area.left) && [y0, y1].contains(&area.bottom));
    }

    #[test]
    fn only_known_options_are_measured(options in any::<u32>()) {
        let known = OPAQUE | CLIPPED | GLYPH_INDEX | IGNORE_LANGUAGE | PAIRS | 0x1_0C01;
        prop_assert_eq!(options_known(options), options | known == known);
    }

    #[test]
    fn the_steps_are_read_as_written(steps in proptest::collection::vec(any::<[i32; 2]>(), 0..6), pairs in any::<bool>()) {
        let options = if pairs { PAIRS } else { 0 };
        let flat: Vec<i32> = if pairs { steps.as_flattened().to_vec() } else { steps.iter().map(|step| step[0]).collect() };
        let bytes: Vec<u8> = flat.iter().flat_map(|step| step.to_le_bytes()).collect();
        let len = u32::try_from(steps.len()).expect("短い列");
        prop_assert_eq!(pace_bytes(len, pairs), Some(bytes.len()));
        let want = if pairs { Pace::Pairs(steps) } else { Pace::Across(flat) };
        prop_assert_eq!(pace_of(&bytes, options), want);
    }

    #[test]
    fn a_mark_is_reached_where_it_lies(mark in point(), origin in point(), blended in any::<bool>()) {
        let marks = if blended {
            Marks::Blended(BTreeMap::from([((mark.x, mark.y), Levels::default())]))
        } else {
            Marks::Solid(BTreeSet::from([(mark.x, mark.y)]))
        };
        let at = Point { x: mark.x.saturating_add(origin.x), y: mark.y.saturating_add(origin.y) };
        let pixel = Area { left: at.x, top: at.y, right: at.x.saturating_add(1), bottom: at.y.saturating_add(1) };
        prop_assert!(reaches(&marks, &pixel, origin));
        let beside = Area { left: pixel.right, ..pixel };
        let beside = Area { right: pixel.right.saturating_add(1), ..beside };
        prop_assert!(!reaches(&marks, &beside, origin));
        let want = if blended { Stroke::Mix(Levels::default()) } else { Stroke::Ink };
        prop_assert_eq!(stroke_at(&marks, Pixel { at, origin }), want);
        prop_assert_eq!(stroke_at(&marks, Pixel { at: Point { x: pixel.right, y: at.y }, origin }), Stroke::Keep);
    }

    #[test]
    fn only_direct_colour_depths_are_mixed(old in any::<u32>()) {
        let ink = Rgb { red: 1, green: 2, blue: 3 };
        for depth in [Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565] {
            prop_assert_eq!(mixed(depth, &[], ink, old, Levels::default()), None);
        }
        prop_assert!(mixed(Depth::Rgb32, &[], ink, old, Levels::default()).is_some());
    }
}
