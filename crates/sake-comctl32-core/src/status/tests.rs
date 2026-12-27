use super::paint::{Draw, Room, Shade, ground};
use super::{LIMIT, Letters, Part, Status, grip, height, measured, placing, seat};
use sake_geom::{Rect, Size};

fn held(ends: &[i32]) -> Status {
    let mut status = Status { parts: Vec::new(), font: 1, lent: false, version6: false, height: 22 };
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
fn a_small_font_keeps_the_least_height() {
    assert_eq!(height(Letters { tall: 26, leading: 2 }, false), 32);
    assert_eq!(height(Letters { tall: 9, leading: 1 }, false), 20);
    assert_eq!(height(Letters { tall: 15, leading: 3 }, false), 22);
    assert_eq!(height(Letters { tall: 15, leading: 3 }, true), 23);
}

#[test]
fn parts_are_painted_inside_the_bar() {
    let status = held(&[60, 110, -1]);
    let client = Size { width: 160, height: 20 };
    let draws = status.paint(client, Room { grip: 0, tall: 13 }).unwrap();
    assert!(draws.iter().all(|draw| match draw {
        Draw::Fill(rect, _) => rect.left >= 0 && rect.right <= client.width && rect.bottom <= client.height,
        Draw::Text { within, .. } => within.right <= client.width && within.bottom <= client.height,
    }));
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
        let tall = height(Letters { tall: 15, leading: 3 }, version6);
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

proptest::proptest! {
    /// 版 5.82 の帯は 20 以上で、書体より高い。版 6 の高さは行間に依らない。
    #[test]
    fn height_holds_the_font(tall in 0i32..200, leading in 0i32..20) {
        let classic = height(Letters { tall, leading }, false);
        proptest::prop_assert!(classic >= 20 && classic > tall);
        proptest::prop_assert_eq!(height(Letters { tall, leading }, true), height(Letters { tall, leading: 0 }, true));
    }

    /// `paint` の描くものは、どの区画の並びでも帯の中に収まる。
    #[test]
    fn paint_stays_inside(width in 40i32..600, tall in 1i32..40, ends in proptest::collection::vec(4i32..30, 1..4), grip in proptest::bool::ANY, version6 in proptest::bool::ANY) {
        let mut at = 0i32;
        let mut list: Vec<i32> = Vec::new();
        for step in ends {
            at = at.saturating_add(step);
            list.push(at);
        }
        list.push(-1);
        let mut status = held(&list);
        status.version6 = version6;
        let client = Size { width, height: 20 };
        let side = if grip { 18 } else { 0 };
        if let Some(draws) = status.paint(client, Room { grip: side, tall }) {
            for draw in draws {
                match draw {
                    Draw::Fill(rect, _) => proptest::prop_assert!(rect.right <= client.width && rect.bottom <= client.height),
                    Draw::Text { within, .. } => proptest::prop_assert!(within.right <= client.width && within.bottom <= client.height),
                }
            }
        }
    }
}

proptest::proptest! {
    /// 地はまず帯の全体を面の色で塗り、版 6 だけが上の端の行に線を足す。
    #[test]
    fn the_ground_covers_the_bar(width in 0i32..900, tall in 0i32..100, version6 in proptest::bool::ANY) {
        let whole = Rect { left: 0, top: 0, right: width, bottom: tall };
        let draws = ground(Size { width, height: tall }, version6);
        proptest::prop_assert_eq!(draws.first(), Some(&Draw::Fill(whole, Shade::Face)));
        proptest::prop_assert_eq!(draws.len(), if version6 { 2 } else { 1 });
    }
}
