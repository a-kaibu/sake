//! 子のウィンドウの置き方と、親への知らせの語。

pub mod parent;
#[cfg(kani)]
mod proofs;
pub mod showing;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

use crate::bar::SM_CXVSCROLL;

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// y だけが CW_USEDEFAULT の子のウィンドウの上の、画面の座標。
const UNSET_TOP: i32 = -32768;
/// WS_VSCROLL。
const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
const WS_HSCROLL: u32 = 0x0010_0000;
/// 横のバーの高さ (SM_CYHSCROLL)。
const SM_CYHSCROLL: i32 = 17;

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

/// 子のウィンドウの CreateWindowEx が使う位置と大きさ。x が CW_USEDEFAULT なら x と y を、cx が CW_USEDEFAULT なら cx と cy を 0 にする
/// (CREATESTRUCT にもこの値が見える。Windows 実機 guest/childdef.golden)。
///
/// # 契約
/// - 後: 上の通りで、他は渡した値 @test(defaults_replace_pairs) @kani(user_child_born)
#[must_use]
pub const fn defaulted(Asked { x, y, cx, cy }: Asked) -> Asked {
    let (x, y) = if x == CW_USEDEFAULT { (0, 0) } else { (x, y) };
    let (cx, cy) = if cx == CW_USEDEFAULT { (0, 0) } else { (cx, cy) };
    Asked { x, y, cx, cy }
}

/// 作る子ウィンドウの、画面の座標の長方形。`asked` は [`defaulted`] の後の値。
///
/// # 契約
/// - 後: 左上は `origin` に (x, y) を足した点 (32 ビットで回る)。y が CW_USEDEFAULT なら上は画面の -32768。大きさは (cx, cy) で、負は 0
///   (Windows 実機 guest/childdef.golden) @test(born_children_keep_no_negative_size) @kani(user_child_born)
#[must_use]
pub const fn born(origin: Point<i32>, Asked { x, y, cx, cy }: Asked) -> Rect<i32> {
    let left = origin.x.wrapping_add(x.cast_signed());
    let top = if y == CW_USEDEFAULT { UNSET_TOP } else { origin.y.wrapping_add(y.cast_signed()) };
    let width = if cx.cast_signed() < 0 { 0 } else { cx.cast_signed() };
    let height = if cy.cast_signed() < 0 { 0 } else { cy.cast_signed() };
    Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) }
}

/// 子のウィンドウの、枠の内側 `client` の右と下から様式 `style` のスクロールバーを除いたクライアントの長方形 (Windows 実機 guest/edgesmall.golden)。
/// 縦のバーは幅が 17 以上なら除き、横のバーは高さが 17 より大きいときだけ除く。空の長方形からは何も除かない。
///
/// # 契約
/// - 拒む: 幅か高さが負なら `None` (測っていない)
/// - 後: 上の通りで、左上は同じ @test(bars_leave_a_small_child_alone) @test(sake::guests edgesmall::the_default_host_matches_windows)
#[must_use]
pub const fn barred(client: Rect<i32>, style: u32) -> Option<Rect<i32>> {
    let (width, height) = (client.right.saturating_sub(client.left), client.bottom.saturating_sub(client.top));
    if width < 0 || height < 0 {
        return None;
    }
    if width == 0 || height == 0 {
        return Some(client);
    }
    let right = if style & WS_VSCROLL != 0 && width >= SM_CXVSCROLL { client.right.saturating_sub(SM_CXVSCROLL) } else { client.right };
    let bottom = if style & WS_HSCROLL != 0 && height > SM_CYHSCROLL { client.bottom.saturating_sub(SM_CYHSCROLL) } else { client.bottom };
    Some(Rect { left: client.left, top: client.top, right, bottom })
}

/// スクロールバーの様式 `style` の子の、バーを含むクライアントの大きさ。
///
/// # 契約
/// - 後: WS_VSCROLL なら幅に SM_CXVSCROLL、WS_HSCROLL なら高さに SM_CYHSCROLL を足す @test(bars_give_their_room_back)
#[must_use]
pub fn unbarred(client: Size<u32>, style: u32) -> Size<u32> {
    let bar = |flag: u32, size: i32| if style & flag != 0 { size.unsigned_abs() } else { 0 };
    Size { width: client.width.saturating_add(bar(WS_VSCROLL, SM_CXVSCROLL)), height: client.height.saturating_add(bar(WS_HSCROLL, SM_CYHSCROLL)) }
}

/// 題名の欄の無い枠の内側 `client` の右と下から、様式 `style` のスクロールバーを除いたクライアントの長方形。
///
/// # 契約
/// - 拒む: 枠の内側がバーより大きくなければ `None`
/// - 後: WS_VSCROLL なら右から SM_CXVSCROLL、WS_HSCROLL なら下から SM_CYHSCROLL を除いた長方形 @kani(user_frame_without_bars) @test(sake::guests wizform::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Rect<i32>, u32) -> Option<Rect<i32>>)]
pub const fn without_bars(client: Rect<i32>, style: u32) -> Option<Rect<i32>> {
    let mut inner = client;
    if style & WS_VSCROLL != 0 {
        let Some(right) = client.right.checked_sub(SM_CXVSCROLL) else { return None };
        if right <= client.left {
            return None;
        }
        inner.right = right;
    }
    if style & WS_HSCROLL != 0 {
        let Some(bottom) = client.bottom.checked_sub(SM_CYHSCROLL) else { return None };
        if bottom <= client.top {
            return None;
        }
        inner.bottom = bottom;
    }
    Some(inner)
}

/// ウィンドウの WM_NCCALCSIZE のクライアントの長方形。子 (`child`) はバーより小さくても答え ([`barred`])、他は [`without_bars`]。
///
/// # 契約
/// - 拒む: 二つのどちらかが拒めば `None`
/// - 後: 上の通り @test(a_child_keeps_small_clients_and_others_refuse_them) @test(sake::guests edgesmall::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Rect<i32>, u32, bool) -> Option<Rect<i32>>)]
pub const fn client_after_bars(client: Rect<i32>, style: u32, child: bool) -> Option<Rect<i32>> {
    if child { barred(client, style) } else { without_bars(client, style) }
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
