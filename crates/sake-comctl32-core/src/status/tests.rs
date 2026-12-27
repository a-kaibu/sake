use super::{LIMIT, Part, Status, grip, height, measured, placing, seat};
use sake_geom::{Rect, Size};

fn held(ends: &[i32]) -> Status {
    let mut status = Status { parts: Vec::new(), font: 1, version6: false, height: 22 };
    status.set_ends(ends);
    status
}

#[test]
fn only_the_measured_ends() {
    assert!(measured(&[220, 320, 420, -1]));
    assert!(measured(&[100, 200]));
    assert!(!measured(&[]));
    assert!(!measured(&[-1, 200]));
    assert!(!measured(&[100, -2]));
    let many = vec![1; usize::try_from(LIMIT).unwrap().wrapping_add(1)];
    assert!(!measured(&many));
}

#[test]
fn only_a_sizable_parent_has_a_grip() {
    assert_eq!(grip(0x00CF_0000, false), Some(18));
    assert_eq!(grip(0x00CF_0000, true), Some(16));
    assert_eq!(grip(0x5000_0000, false), Some(0));
    assert_eq!(grip(0x01CF_0000, false), None);
    assert_eq!(held(&[900]).rects(Size { width: 100, height: 22 }, 0), None);
}

#[test]
fn the_bar_sits_at_the_bottom() {
    let at = seat(Size { width: 584, height: 361 }, 22);
    assert_eq!(at, Rect { left: 0, top: 339, right: 584, bottom: 361 });
    assert_eq!(placing(at), [0, 339, 584, 22]);
}

proptest::proptest! {
    /// 帯は親の下の端に接し、親の幅を持つ。
    #[test]
    fn the_seat_touches_the_bottom(width in 0i32..2000, tall in 0i32..2000, own in 0i32..100) {
        let at = seat(Size { width, height: tall }, own);
        proptest::prop_assert_eq!(placing(at), [0, tall.wrapping_sub(own).cast_unsigned(), width.cast_unsigned(), own.cast_unsigned()]);
    }

    /// つまみがあれば区画はつまみの左に収まる。
    #[test]
    fn parts_stay_inside_the_bar(ends in proptest::collection::vec(0i32..900, 1..8), width in 40i32..900, version6 in proptest::bool::ANY) {
        let tall = height(15, version6);
        let held_grip = grip(0x00CF_0000, version6).unwrap();
        let rects = held(&ends).rects(Size { width, height: tall }, held_grip).unwrap();
        proptest::prop_assert_eq!(rects.len(), ends.len());
        for rect in rects {
            proptest::prop_assert!(rect.left <= width.wrapping_sub(held_grip));
            proptest::prop_assert!(rect.right <= width.wrapping_sub(held_grip));
            proptest::prop_assert_eq!(rect.bottom, tall);
        }
    }

    /// 区画を替えても残る区画の文字は変わらない。
    #[test]
    fn texts_stay_with_their_parts(before in 1usize..6, after in 1usize..6) {
        let mut status = held(&vec![10; before]);
        for (part, unit) in status.parts.iter_mut().zip(1u16..) {
            part.text = vec![unit];
        }
        let kept = status.parts.clone();
        status.set_ends(&vec![20; after]);
        proptest::prop_assert_eq!(status.parts.len(), after);
        for (now, was) in status.parts.iter().zip(&kept) {
            proptest::prop_assert_eq!(&now.text, &was.text);
        }
        for part in status.parts.iter().skip(before) {
            proptest::prop_assert_eq!(part, &Part { end: 20, text: Vec::new() });
        }
    }
}
