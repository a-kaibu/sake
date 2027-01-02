//! 長方形と点の座標の、任意の値で成り立つ性質の証明。

use super::{Point, Rect};

/// a と b の正確な差の下位 32 ビットを非負の値で返す。
fn displacement(a: i32, b: i32) -> i64 {
    (i64::from(a) - i64::from(b)) & 0xffff_ffff
}

/// 任意の原点と点。32 ビットの両端でも相互に逆で、各軸の変位が原点に等しい。
#[kani::proof]
#[kani::unwind(1)]
fn user_client_coordinates() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let client = Rect { left, top, right, bottom };
    let pt = Point { x, y };
    let screen = client.to_screen(pt);
    assert_eq!(client.to_client(screen), pt);
    assert_eq!(client.to_screen(client.to_client(pt)), pt);
    assert_eq!(displacement(screen.x, x), i64::from(left.cast_unsigned()));
    assert_eq!(displacement(screen.y, y), i64::from(top.cast_unsigned()));
}

/// 各軸の非負の長さと左上からの距離。逆転した軸の長さは 0 で、点を含まない。
#[kani::proof]
#[kani::unwind(1)]
fn user_rect_geometry() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let width = i64::from(left.abs_diff(left.max(right)));
    let height = i64::from(top.abs_diff(top.max(bottom)));
    let size = rect.size();
    assert_eq!((i64::from(size.width), i64::from(size.height)), (width, height));
    let dx = i64::from(x) - i64::from(left);
    let dy = i64::from(y) - i64::from(top);
    assert_eq!(rect.contains(Point { x, y }), (0..width).contains(&dx) && (0..height).contains(&dy));
}

/// ビット位置を固定した一つの 128 ビット値と照合する。読み書き双方の同じ誤りも検出する。
#[kani::proof]
#[kani::unwind(6)]
fn user_rect_byte_order() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let word = |x: i32| u128::from(x.cast_unsigned());
    let packed = word(left) | (word(top) << 32) | (word(right) << 64) | (word(bottom) << 96);
    assert_eq!(u128::from_le_bytes(rect.bytes()), packed);
    assert_eq!(Rect::from_bytes(packed.to_le_bytes()), rect);
}
