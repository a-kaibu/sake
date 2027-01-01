//! 矩形を写す性質。

use proptest::prelude::*;
use sake_geom::Size;

use super::*;
use crate::frame::OFFSCREEN;

fn corners([left, bottom, right, top]: [i32; 4]) -> Corners {
    Corners { left, bottom, right, top }
}

proptest! {
    #[test]
    fn arguments_are_checked(mask: u32, filter in prop_oneof![Just(NEAREST), Just(LINEAR), any::<u32>()]) {
        let full = corners([0, 0, 1, 1]);
        let answer = Blit { from: full, to: full, mask, filter }.planes();
        let depth = mask & 0x500 != 0;
        let expected = if mask & !0x4500 != 0 {
            Some(GlError::InvalidValue)
        } else if filter != NEAREST && filter != LINEAR {
            Some(GlError::InvalidEnum)
        } else {
            (filter == LINEAR && depth).then_some(GlError::InvalidOperation)
        };
        prop_assert_eq!(answer.err(), expected);
    }

    /// 同じ大きさの矩形は、画素ごとに写り、隅の順が逆の軸は裏返る。
    #[test]
    fn pixels_follow_the_corners(width in 1u32..6, height in 1u32..6, across: bool, down: bool, linear: bool) {
        let size = Size { width, height };
        let (mut from, mut into) = (Frame::new(OFFSCREEN, size), Frame::new(OFFSCREEN, size));
        for (value, held) in (1..).zip(&mut from.front) {
            *held = value;
        }
        let [wide, high] = [width, height].map(|side| i32::try_from(side).unwrap());
        let turned = |flip: bool, end: i32| if flip { [end, 0] } else { [0, end] };
        let ([left, right], [bottom, top]) = (turned(across, wide), turned(down, high));
        let blit = Blit { from: corners([0, 0, wide, high]), to: corners([left, bottom, right, top]), mask: 0x4000, filter: if linear { LINEAR } else { NEAREST } };
        let groups = Groups::new(OFFSCREEN, size);
        let mut groups = groups;
        groups.color.draw = crate::names::Side::Front;
        blit.run(Read { frame: &from, color: Some(Plane::Front) }, &mut into, &groups, blit.planes().unwrap()).unwrap();
        for y in 0..height {
            for x in 0..width {
                let (column, row) = (if across { width.saturating_sub(x).saturating_sub(1) } else { x }, if down { height.saturating_sub(y).saturating_sub(1) } else { y });
                prop_assert_eq!(into.pixels(Plane::Front)[into.spot(x, y).unwrap()], from.pixels(Plane::Front)[from.spot(column, row).unwrap()]);
            }
        }
    }
}

proptest! {
    #[test]
    fn flipped_rectangles_are_not_scaled(left in -50i32..50, bottom in -50i32..50, width in 0i32..20, height in 0i32..20, shift in -30i32..30, more in 1i32..9) {
        let (right, top) = (left.wrapping_add(width), bottom.wrapping_add(height));
        let moved = |at: i32| at.wrapping_add(shift);
        let flipped = [moved(right), moved(top), moved(left), moved(bottom)];
        let from = corners([left, bottom, right, top]);
        let blit = |to| Blit { from, to: corners(to), mask: 0x4000, filter: NEAREST };
        prop_assert!(!blit(flipped).is_scaled());
        let [a, b, c, d] = flipped;
        prop_assert!(blit([a, b, c, d.wrapping_sub(more)]).is_scaled());
    }
}
