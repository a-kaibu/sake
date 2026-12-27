//! 並びの区切り・タブの位置・揃え方の証明 (docs/proofs.tsv)。

use super::{Align, Piece, TabStep, piece};
use sake_geom::{Point, Size};
use sake_raster::gdi::region::Area;

/// 行の終わりは CR と LF だけ、二文字を取るのは違う二つの行の終わりか、印を読むときの `&&` だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_draw_text_piece() {
    let (first, second, marks): (u16, Option<u16>, bool) = kani::any();
    let (found, taken) = piece(first, second, marks);
    let ends = |unit: u16| unit == 13 || unit == 10;
    assert_eq!(found == Piece::Break, ends(first));
    assert_eq!(found == Piece::Tab, first == 9);
    assert_eq!(found == Piece::Mark, marks && first == 38 && second != Some(38));
    let pair = ends(first) && second.is_some_and(|second| ends(second) && second != first) || marks && first == 38 && second == Some(38);
    assert_eq!(taken, if pair { 2 } else { 1 });
    if let Piece::Letter(letter) = found {
        assert_eq!(letter, first);
    }
    kani::cover!(pair && marks);
    kani::cover!(found == Piece::Mark);
}

/// タブの行き先は今より右の一番近い倍数 (測った書体の幅の 40・48・56)。
#[kani::proof]
#[kani::unwind(4)]
fn user_draw_text_tab() {
    let at: i32 = kani::any();
    for average in [5, 6, 7] {
        let step = average * 8;
        let Some(tabs) = TabStep::of(average) else { panic!("小さい幅の間隔は収まる") };
        match tabs.after(at) {
            Some(next) => {
                assert!(at >= 0 && next > at && next % step == 0);
                assert!(next - at <= step);
            }
            None => assert!(at < 0 || at > i32::MAX - step),
        }
    }
    kani::cover!(TabStep::of(5).and_then(|tabs| tabs.after(at)).is_some());
    assert!(TabStep::of(0).and_then(|tabs| tabs.after(at)).is_none());
}

#[kani::proof]
#[kani::unwind(1)]
fn user_caption_align() {
    let flags: u32 = kani::any();
    let align = Align::of(flags);
    assert_eq!(align == Some(Align::Left), flags == 0x44);
    assert_eq!(align == Some(Align::Center), flags == 0x45);
    assert_eq!(align == Some(Align::Right), flags == 0x46);
    assert_eq!(align.is_none(), flags < 0x44 || flags > 0x46);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_caption_start() {
    let (left, right, width): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(width >= 0);
    let room = Area { left: i64::from(left), top: 0, right: i64::from(right), bottom: 0 };
    let width = i64::from(width);
    assert_eq!(Align::Left.start(room, width), room.left);
    assert_eq!(Align::Right.start(room, width), room.right - width);
    let from = Align::Center.start(room, width);
    let uneven = room.right - width + room.left - 2 * from;
    assert!(uneven == 0 || uneven == 1);
    assert!(from <= room.left || room.right - room.left > width);
}

/// 左上はそのままで、右下との差が文字の大きさ。任意の座標と大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_measured_text_rect() {
    let at = Point { x: kani::any::<i32>(), y: kani::any() };
    let size = Size { width: kani::any::<i32>(), height: kani::any() };
    let found = crate::insets::wrapped(at, size);
    assert!((found.left, found.top) == (at.x, at.y));
    assert!((found.right.wrapping_sub(found.left), found.bottom.wrapping_sub(found.top)) == (size.width, size.height));
}
