use super::{Format, Inked, gray};
use proptest::prelude::*;
use sake_geom::{Point, Size};

proptest! {
    #[test]
    fn the_glyph_index_bit_is_split_off(asked in any::<u32>()) {
        let format = Format::of(asked);
        prop_assert_eq!(format.form & 0x80, 0);
        prop_assert_eq!(format.form | if format.indexed { 0x80 } else { 0 }, asked);
    }

    #[test]
    fn the_gray_grows_with_the_coverage(covered in 0u8..u8::MAX) {
        prop_assert!(gray(covered) <= gray(covered.saturating_add(1)));
        prop_assert_eq!(gray(covered) == 0, covered <= 1);
        prop_assert_eq!(gray(covered) == 255, covered >= 16);
    }

    #[test]
    fn the_struck_box_holds_exactly_the_lit_dots(cell in (1u8..12, 1u8..12), dots in proptest::collection::vec((0u8..12, 0u8..12), 0..8), bearing in any::<(i8, i8)>()) {
        let lit = |dot: Point<u8>| dot.x < cell.0 && dot.y < cell.1 && dots.contains(&(dot.x, dot.y));
        let inked = Inked::struck(Size { width: cell.0, height: cell.1 }, Point { x: bearing.0, y: bearing.1 }, lit).unwrap();
        let inside: Vec<(u8, u8)> = dots.iter().copied().filter(|&(x, y)| x < cell.0 && y < cell.1).collect();
        if inside.is_empty() {
            prop_assert_eq!(inked, Inked::blank());
        } else {
            let left = inside.iter().map(|dot| dot.0).min().unwrap();
            let top = inside.iter().map(|dot| dot.1).min().unwrap();
            prop_assert_eq!(inked.origin, Point { x: i32::from(bearing.0).saturating_add(left.into()), y: i32::from(bearing.1).saturating_sub(top.into()) });
            prop_assert_eq!(inked.levels.len(), usize::try_from(inked.size.width.saturating_mul(inked.size.height)).unwrap());
            for (x, y) in inside {
                let at = i32::from(y.saturating_sub(top)).saturating_mul(inked.size.width).saturating_add(x.saturating_sub(left).into());
                prop_assert_eq!(inked.levels[usize::try_from(at).unwrap()], u8::MAX);
            }
        }
    }

    #[test]
    fn the_area_is_the_box_below_the_pen(size in (1i32..99, 1i32..99), origin in (-99i32..99, -99i32..99)) {
        let inked = Inked { size: Size { width: size.0, height: size.1 }, origin: Point { x: origin.0, y: origin.1 }, levels: vec![0] };
        let area = inked.area().unwrap();
        prop_assert_eq!((area.left, area.top, area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top)), (origin.0, origin.1.saturating_neg(), size.0, size.1));
        prop_assert_eq!(Inked::blank().area().unwrap(), sake_geom::Rect { left: 0, top: 0, right: 0, bottom: 0 });
    }
}
