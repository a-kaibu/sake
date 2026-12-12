//! user32 の座標計算。ゲストの読み書きとウィンドウの検索は範囲外。

use super::{Point, Rect, frame::Insets, monitors, rects};

/// # 契約
/// - 前: なし
/// - 後: a と b の正確な差の下位 32 ビットを非負の値で返す
fn displacement(a: i32, b: i32) -> i64 {
    (i64::from(a) - i64::from(b)) & 0xffff_ffff
}

/// 任意の原点と点。32 ビットの両端でも相互に逆で、各軸の変位が原点に等しい。
#[kani::proof]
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
    let edge = i64::from(border.cast_unsigned());
    assert_eq!(displacement(left, window.left), edge);
    assert_eq!(displacement(top, window.top), i64::from(upper.cast_unsigned()));
    assert_eq!(displacement(window.right, right), edge);
    assert_eq!(displacement(window.bottom, bottom), edge);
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

/// 32 ビットで回る各軸の変位。右・下は共通、左・上だけが反対方向。
#[kani::proof]
fn user_rect_displacements() {
    let rect: [i32; 4] = kani::any();
    let [dx, dy]: [i32; 2] = kani::any();
    let [l, t, r, b] = rect;
    let [x0, y0, x1, y1] = rects::offset(rect, dx, dy);
    let [a0, b0, a1, b1] = rects::inflate(rect, dx, dy);
    let (x, y) = (i64::from(dx.cast_unsigned()), i64::from(dy.cast_unsigned()));
    assert_eq!((displacement(x0, l), displacement(y0, t)), (x, y));
    assert_eq!((displacement(x1, r), displacement(y1, b)), (x, y));
    assert_eq!((displacement(l, a0), displacement(t, b0)), (x, y));
    assert_eq!((x1, y1), (a1, b1));
}

/// 窓を縮めてから逆転を取り除く。逆に枠を広げた窓なら元の矩形を左上に揃えたものに戻る。
#[kani::proof]
fn user_client_edges() {
    let [left, top, right, bottom, border, upper]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let insets = Insets { border, top: upper };
    let client = insets.client(insets.window(rect));
    assert_eq!(client.left, left);
    assert_eq!(client.top, top);
    assert_eq!(client.right, right.max(left));
    assert_eq!(client.bottom, bottom.max(top));
}

/// 四辺を独立に画面の端に丸める。空を左上の点に読み替えるのは検索だけ。
#[kani::proof]
fn user_monitor_overlap() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let inside = left.cast_unsigned() < 1024 && top.cast_unsigned() < 768;
    assert_eq!(monitors::screen().contains(Point { x: left, y: top }), inside);
    let (l, r) = (left.clamp(0, 1024), right.clamp(0, 1024));
    let (t, b) = (top.clamp(0, 768), bottom.clamp(0, 768));
    let overlap = l < r && t < b;
    assert_eq!(monitors::clipped(rect), overlap.then_some(Rect { left: l, top: t, right: r, bottom: b }));
    assert_eq!(monitors::on_screen(rect), if left < right && top < bottom { overlap } else { inside });
}
