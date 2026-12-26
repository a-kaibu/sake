//! 枠の幅の、任意の値についての性質。

use sake_geom::Rect;

use super::Insets;

/// a と b の正確な差の下位 32 ビットを非負の値で返す。
fn displacement(a: i32, b: i32) -> i64 {
    (i64::from(a) - i64::from(b)) & 0xffff_ffff
}

/// 枠を付けた四辺の変位。様式から幅を選ぶ処理は別の全数試験で確かめる。
#[kani::proof]
#[kani::unwind(1)]
fn user_window_edges() {
    let [left, top, right, bottom, border, upper, inner]: [i32; 7] = kani::any();
    let window = Insets { border, top: upper, edge: inner }.window(Rect { left, top, right, bottom });
    let edge = i64::from(border.wrapping_add(inner).cast_unsigned());
    assert_eq!(displacement(left, window.left), edge);
    assert_eq!(displacement(top, window.top), i64::from(upper.wrapping_add(inner).cast_unsigned()));
    assert_eq!(displacement(window.right, right), edge);
    assert_eq!(displacement(window.bottom, bottom), edge);
}

/// 窓を縮めてから逆転を取り除く。逆に枠を広げた窓なら元の矩形を左上に揃えたものに戻る。
#[kani::proof]
#[kani::unwind(1)]
fn user_client_edges() {
    let [left, top, right, bottom, border, upper]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let insets = Insets { border, top: upper, edge: 0 };
    let client = insets.client(insets.window(rect));
    assert_eq!(client.left, left);
    assert_eq!(client.top, top);
    assert_eq!(client.right, right.max(left));
    assert_eq!(client.bottom, bottom.max(top));
}

/// WS_EX_CLIENTEDGE の幅は、幅と高さがどちらもその二倍に足りるときだけ、四辺を同じだけ縮める。任意の左上と大きさ (端で回らないもの)。
#[kani::proof]
#[kani::unwind(1)]
fn user_client_edge_room() {
    let [left, top, width, height]: [i32; 4] = kani::any();
    kani::assume(width >= 0 && height >= 0);
    let (Some(right), Some(bottom)) = (left.checked_add(width), top.checked_add(height)) else { return };
    let rect = Rect { left, top, right, bottom };
    let client = Insets { border: 0, top: 0, edge: 2 }.client(rect);
    if width >= 4 && height >= 4 {
        assert_eq!(client, Rect { left: left + 2, top: top + 2, right: right - 2, bottom: bottom - 2 });
    } else {
        assert_eq!(client, rect);
    }
}
