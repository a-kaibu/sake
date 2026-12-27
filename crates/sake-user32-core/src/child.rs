//! 子のウィンドウの置き方と、親への知らせの語。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect};

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;

/// CreateWindowExA に渡した子の位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// X。
    pub x: u32,
    /// Y。
    pub y: u32,
    /// 幅。
    pub cx: u32,
    /// 高さ。
    pub cy: u32,
}

/// 親のクライアントの左上 `origin` からの位置と大きさ `asked` の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: 負か CW_USEDEFAULT の大きさか、CW_USEDEFAULT の位置 (Windows で測っていない) なら `None`
/// - 後: 左上は `origin` に (x, y) を足した点 (32 ビットで回る)、大きさは (cx, cy) @test(children_are_placed_from_the_parent) @kani(user_child_rect)
#[must_use]
pub const fn placed(origin: Point<i32>, Asked { x, y, cx, cy }: Asked) -> Option<Rect<i32>> {
    if cx.cast_signed() < 0 || cy.cast_signed() < 0 || x == CW_USEDEFAULT || y == CW_USEDEFAULT {
        return None;
    }
    let left = origin.x.wrapping_add(x.cast_signed());
    let top = origin.y.wrapping_add(y.cast_signed());
    Some(Rect { left, top, right: left.wrapping_add(cx.cast_signed()), bottom: top.wrapping_add(cy.cast_signed()) })
}

/// 親への WM_PARENTNOTIFY の wParam: 下の語は知らせ `event` (WM_CREATE か WM_DESTROY)、上の語は番号 `id` の下の 16 ビット。
///
/// # 契約
/// - 後: 上の語 (guest/childwin.golden の third: 番号 0x12345 は 0x2345) @test(the_notification_packs_the_id) @kani(user_child_notify)
#[must_use]
pub const fn notification(event: Notice) -> u32 {
    let ([e0, e1, ..], [i0, i1, ..]) = (event.message.to_le_bytes(), event.id.to_le_bytes());
    u32::from_le_bytes([e0, e1, i0, i1])
}

/// 親への知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// 知らせるメッセージ。
    pub message: u32,
    /// 子の番号。
    pub id: u32,
}
