use crate::geom::Point;
use proptest::prelude::*;

use crate::gdi::colormap::Colormap;

use super::{Corner, Dither, Ink, Rect, extent, longest, rectangle, triangles};

fn corner(x: i32, y: i32, color: u16) -> Corner {
    Corner { x, y, color: [color; 4] }
}

#[test]
fn coordinates_past_the_edge_are_refused() {
    let inside = [corner(-(1 << 27), 0, 0), corner(1 << 27, 5, 0)];
    assert_eq!(extent(&inside, [0, 1]), Some(Rect { left: -(1 << 27), top: 0, right: 1 << 27, bottom: 5 }));
    assert_eq!(extent(&[corner((1 << 27) + 1, 0, 0)], [0]), None);
}

#[test]
fn a_pixel_takes_the_top_bytes() {
    let sum = [0x11ff_ffff_ffff_ffff, 0x2200_0000_0000_0000, 0x3300_0000_0000_0000, 0x4400_0000_0000_0000];
    assert_eq!(Ink::Bgra32.encode(sum, Point { x: 0, y: 0 }), Some(0x4433_2211));
    assert_eq!(Ink::Bgr24.encode(sum, Point { x: 0, y: 0 }), Some(0x0033_2211));
}

/// 5 ビットの段の間の色は、位置のしきい値で上か下になる。最大を超える分は最大にする。
#[test]
fn sixteen_bit_inks_dither_by_position() {
    // 青は段 1.5、緑は 6 ビットで段 1、赤は最大を超える。
    let sum = [0x0c00 << 48, 0x0400 << 48, 0xff00 << 48, 0];
    assert_eq!(Ink::Rgb565.encode(sum, Point { x: 0, y: 0 }), Some(31 << 11 | 1 << 5 | 1));
    assert_eq!(Ink::Rgb565.encode(sum, Point { x: 1, y: 0 }), Some(31 << 11 | 1 << 5 | 2));
    assert_eq!(Ink::Rgb555.encode(sum, Point { x: 0, y: 0 }), Some(31 << 10 | 1));
    assert_eq!(Ink::Rgb555.encode(sum, Point { x: 1, y: 0 }), Some(31 << 10 | 1 << 5 | 2));
}

/// 灰色は 3 色が一緒に段を変えるので、黒か中の灰色のどちらかになる。
#[test]
fn indexed_inks_share_one_threshold() {
    let map = Colormap::new(&[[0, 0, 0], [128, 128, 128], [255, 255, 255]]);
    let gray = [0x4000 << 48; 4];
    let ink = Ink::Indexed(&map, Dither::Cube3);
    // しきい値 8 では 64 + 8 が黒の段、104 では中の段。
    assert_eq!([ink.encode(gray, Point { x: 0, y: 0 }), ink.encode(gray, Point { x: 0, y: 1 })], [Some(0), Some(1)]);
    let white = [0xffff << 48; 4];
    assert_eq!(Ink::Indexed(&map, Dither::Bilevel).encode(white, Point { x: 3, y: 5 }), Some(2));
}

/// 6 画素で 0xfb から 0xfd への歩みは割り切れないので、3 画素目はちょうど 0xfc になるはずが一つ下になる。
#[test]
fn a_ramp_adds_truncated_steps() {
    let ramp = rectangle([corner(6, 2, 0xfd00), corner(0, 0, 0xfb00)], false);
    assert_eq!(ramp.area(), Rect { left: 0, top: 0, right: 6, bottom: 2 });
    let red = |x| Ink::Bgr24.encode(ramp.span(1).at(x), Point { x, y: 1 }).map(|raw| raw >> 16);
    assert_eq!([0, 2, 3, 4].map(red), [0xfb, 0xfb, 0xfb, 0xfc].map(Some));
    let down = rectangle([corner(4, 7, 0), corner(0, 0, 0x0700)], true);
    assert_eq!([0, 6].map(|y| Ink::Bgra32.encode(down.span(y).at(2), Point { x: 2, y }).map(|raw| raw & 0xff)), [Some(7), Some(1)]);
}

/// 上の辺の行は丸めず、次の行は丸める。3 分の 1 ずつの歩みは切り捨てなので、ちょうどの値は一つ下になる。
#[test]
fn a_flat_top_row_starts_without_the_rounding_half() {
    let corners = vec![corner(0, 0, 0xC000), corner(9, 0, 0), corner(0, 7, 0xC000)];
    let area = Rect { left: 0, top: 0, right: 9, bottom: 7 };
    let (shades, drawn) = triangles(corners, &[[0, 1, 2]], area, area);
    assert!(drawn);
    let at = |y, x| shades.first().and_then(|shade| shade.span(y)).and_then(|span| Ink::Bgra32.encode(span.at(x), Point { x, y })).map(|raw| raw & 0xff);
    assert_eq!([at(0, 0), at(0, 3), at(1, 3)], [Some(0xC0), Some(0x7F), Some(0x80)]);
}

#[test]
fn only_long_triangles_are_split() {
    assert_eq!(longest([corner(0, 0, 0), corner(0x4000, 0, 0), corner(0, 0x4000, 0)]), None);
    assert_eq!(longest([corner(0, 0, 0), corner(0x4001, 0, 0), corner(0x8002, 0, 0)]), None);
    assert_eq!(longest([corner(0, 0, 0), corner(0x8000, 0, 0), corner(0, 0x4000, 0)]), Some([2, 1, 0]));
    assert_eq!(longest([corner(0, 0, 0), corner(0x4000, 0x4000, 0), corner(0x8000, 0, 0)]), Some([0, 2, 1]));
}

proptest! {
    /// 掛かる三角形の描く区間は、clip の行の中で左が右を超えない。分けても同じ。
    #[test]
    fn spans_run_left_to_right(points in prop::array::uniform3((-100_000_i32..100_000, -100_000_i32..100_000))) {
        let corners: Vec<Corner> = points.iter().map(|&(x, y)| corner(x, y, 0xffff)).collect();
        let clip = Rect { left: 0, top: 0, right: 8, bottom: 8 };
        let Some(area) = extent(&corners, [0, 1, 2]) else { return Ok(()) };
        let (shades, _) = triangles(corners, &[[0, 1, 2]], area, clip);
        for shade in shades {
            for y in 0..8 {
                if let Some(span) = shade.span(y) {
                    prop_assert!(span.left <= span.right);
                }
            }
        }
    }
}
