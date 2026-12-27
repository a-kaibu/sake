//! [`super::placement`] の証明。

use sake_geom::Size;

use super::{Asked, placement};

/// 受ける形は、写す先の矩形が (左, 上) から絵の画素の大きさで、転送元が絵の全体になるものだけ。
#[kani::proof]
fn placement_covers_the_whole_picture() {
    let pixels: (u32, u32) = kani::any();
    let himetric: (i32, i32) = kani::any();
    let [x, y, cx, cy, src_x, src_y, src_cx, src_cy] = kani::any::<[i32; 8]>();
    let asked = Asked { x, y, cx, cy, src_x, src_y, src_cx, src_cy };
    let Some((left, top)) = placement(Size { width: pixels.0, height: pixels.1 }, Size { width: himetric.0, height: himetric.1 }, asked) else {
        return;
    };
    // 転送先の二つの角。
    let (to_x, to_y) = (i64::from(x) + i64::from(cx), i64::from(y) + i64::from(cy));
    assert_eq!((i64::from(left), i64::from(top)), (i64::from(x).min(to_x), i64::from(y).min(to_y)));
    assert_eq!((i64::from(cx).unsigned_abs(), i64::from(cy).unsigned_abs()), (u64::from(pixels.0), u64::from(pixels.1)));
    assert!(whole(src_x, src_cx, himetric.0) && whole(src_y, src_cy, himetric.1));
}

/// 一つの軸の転送元の二つの端が、0 と絵の大きさ `size`。
fn whole(from: i32, extent: i32, size: i32) -> bool {
    let (from, to, size) = (i64::from(from), i64::from(from) + i64::from(extent), i64::from(size));
    (from.min(to), from.max(to)) == (size.min(0), size.max(0))
}
