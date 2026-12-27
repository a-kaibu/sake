//! ボタンが離れるのを待つ一覧が、取り出したメッセージをどう扱うか。
//!
//! Windows 実機 (guest/listdrag.golden) で測った決まり:
//! - 押した点の横と縦の [-4, 4) を外れた移動でドラッグが始まる。中の移動は配らずに待ち続ける。
//! - 左か右のボタンが離れると待ちは終わる。押したのと違う左右のボタンを押すメッセージと WM_CANCELMODE でも、同じに終わる
//!   (そのメッセージは残らず、後から来る離れは列に残る)。
//! - キーと他のメッセージは宛先へ配る。

use sake_geom::Point;

use super::mouse::Button;

#[cfg(test)]
mod tests;

const WM_CANCELMODE: u32 = 0x001F;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
/// 中のボタンのダブルクリック (ボタンのメッセージの終わり)。
const WM_MBUTTONDBLCLK: u32 = 0x0209;
/// ドラッグにならない、押した点からの幅 (SM_CXDRAG と SM_CYDRAG)。
const REACH: i32 = 4;

/// 待っている押し方。
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    /// 押したボタン。
    pub button: Button,
    /// 押した点の画面の座標。
    pub at: Point<i32>,
    /// ドラッグを測った組か。
    pub draggable: bool,
}

/// 取り出したメッセージ。
#[derive(Clone, Copy, Debug)]
pub struct Taken {
    /// 番号。
    pub message: u32,
    /// 宛先が一覧か。
    pub own: bool,
    /// メッセージの pt。
    pub pt: Point<i32>,
}

/// 取り出したメッセージの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// 待ちを終える。
    Release,
    /// ドラッグを始める。
    Drag,
    /// 配らずに待つ (境の中の移動)。
    Stay,
    /// 宛先へ配って待つ。
    Dispatch,
    /// 測っていない。
    Unmeasured,
}

/// 押した点からの移動がドラッグになるか。
///
/// # 契約
/// - 後: 横か縦の差が -4 より小さいか 4 以上なら真 @test(the_drag_starts_outside_the_half_open_square)
#[must_use]
pub fn drags(pressed: Point<i32>, to: Point<i32>) -> bool {
    let outside = |from: i32, to: i32| !(-REACH..REACH).contains(&to.saturating_sub(from));
    outside(pressed.x, to.x) || outside(pressed.y, to.y)
}

/// 待つ間に取り出したメッセージの扱い。
///
/// # 契約
/// - 後: 上の決まり。ドラッグを測っていない押し方の境を越える移動、押したのと同じボタンを押すメッセージ、ダブルクリックと
///   中のボタン、他の窓のボタンの離れは測っていない @test(the_wait_ends_only_on_a_release_cancel_or_drag) @test(sake::guests listdrag::the_default_host_matches_windows)
#[must_use]
pub fn waiting(grip: Grip, taken: Taken) -> Waiting {
    let other = match grip.button {
        Button::Left => WM_RBUTTONDOWN,
        Button::Right => WM_LBUTTONDOWN,
    };
    match taken.message {
        WM_LBUTTONUP | WM_RBUTTONUP if taken.own => Waiting::Release,
        WM_CANCELMODE => Waiting::Release,
        WM_MOUSEMOVE if !drags(grip.at, taken.pt) => Waiting::Stay,
        WM_MOUSEMOVE if grip.draggable => Waiting::Drag,
        WM_MOUSEMOVE => Waiting::Unmeasured,
        message if message == other && taken.own => Waiting::Release,
        WM_LBUTTONDOWN..=WM_MBUTTONDBLCLK => Waiting::Unmeasured,
        _ => Waiting::Dispatch,
    }
}
