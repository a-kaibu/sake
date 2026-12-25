use proptest::prelude::*;

use super::{Corner, Rect, extent, longest, pixel, triangles};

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
    assert_eq!(pixel([0x11ff_ffff_ffff_ffff, 0x2200_0000_0000_0000, 0x3300_0000_0000_0000, 0x4400_0000_0000_0000]), 0x4433_2211);
}

/// 上の辺の行は丸めず、次の行は丸める。3 分の 1 ずつの歩みは切り捨てなので、ちょうどの値は一つ下になる。
#[test]
fn a_flat_top_row_starts_without_the_rounding_half() {
    let corners = vec![corner(0, 0, 0xC000), corner(9, 0, 0), corner(0, 7, 0xC000)];
    let area = Rect { left: 0, top: 0, right: 9, bottom: 7 };
    let (shades, drawn) = triangles(corners, &[[0, 1, 2]], area, area);
    assert!(drawn);
    let at = |y, x| shades.first().and_then(|shade| shade.span(y)).map(|span| span.at(x) & 0xff);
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
