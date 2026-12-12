//! user32 の座標計算。ゲストの読み書きとウィンドウの検索は範囲外。

use super::{Point, Rect, frame::Insets};

/// 任意の原点と点。32 ビットの両端でも相互に逆で、各軸の変位が原点に等しい。
#[kani::proof]
fn user_client_coordinates() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let client = Rect { left, top, right, bottom };
    let pt = Point { x, y };
    let screen = client.to_screen(pt);
    assert_eq!(client.to_client(screen), pt);
    assert_eq!(client.to_screen(client.to_client(pt)), pt);
    assert_eq!((i64::from(screen.x) - i64::from(x)) & 0xffff_ffff, i64::from(left.cast_unsigned()));
    assert_eq!((i64::from(screen.y) - i64::from(y)) & 0xffff_ffff, i64::from(top.cast_unsigned()));
}

/// 各軸の非負の長さと左上からの距離。逆転した軸の長さは 0 で、点を含まない。
#[kani::proof]
fn user_rect_geometry() {
    let [left, top, right, bottom, x, y]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let width = i64::from(left.abs_diff(left.max(right)));
    let height = i64::from(top.abs_diff(top.max(bottom)));
    let (w, h) = rect.size();
    assert_eq!((i64::from(w), i64::from(h)), (width, height));
    let dx = i64::from(x) - i64::from(left);
    let dy = i64::from(y) - i64::from(top);
    assert_eq!(rect.contains(Point { x, y }), (0..width).contains(&dx) && (0..height).contains(&dy));
}

/// 枠を付けた四辺の変位。様式から幅を選ぶ処理は別の全数試験で確かめる。
#[kani::proof]
fn user_window_edges() {
    let [left, top, right, bottom, border, upper]: [i32; 6] = kani::any();
    let window = Insets { border, top: upper }.window(Rect { left, top, right, bottom });
    let displacement = |a: i32, b: i32| (i64::from(a) - i64::from(b)) & 0xffff_ffff;
    let edge = i64::from(border.cast_unsigned());
    assert_eq!(displacement(left, window.left), edge);
    assert_eq!(displacement(top, window.top), i64::from(upper.cast_unsigned()));
    assert_eq!(displacement(window.right, right), edge);
    assert_eq!(displacement(window.bottom, bottom), edge);
}
