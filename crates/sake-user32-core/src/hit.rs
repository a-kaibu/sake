//! 枠 (クライアントの外) の点の当たりの規則。WindowFromPoint が手続きに尋ねるかと、WM_NCHITTEST の既定の答え。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_raster::geom::{Point, Size};

/// HTCAPTION。
pub const HTCAPTION: u32 = 2;
/// HTBORDER。
pub const HTBORDER: u32 = 18;
/// WS_CAPTION。
const WS_CAPTION: u32 = 0x00C0_0000;
/// WS_POPUP。
const WS_POPUP: u32 = 0x8000_0000;
/// WS_CHILD。
const WS_CHILD: u32 = 0x4000_0000;
/// WS_THICKFRAME。
const WS_THICKFRAME: u32 = 0x0004_0000;

/// 測った枠の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// 大きさを変えられない枠 (guest/formmove.golden)。
    Fixed,
    /// 大きさを変える枠 (guest/formstay.golden)。
    Sizing,
}

/// 枠の左右と下の縁の幅と、上の縁 (題名の欄まで) の高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// 左右と下の縁。
    pub border: i32,
    /// 上の縁と題名の欄。
    pub top: i32,
}

/// 測った枠の様式か: 題名の欄がある、ポップアップでも子でもないウィンドウ。
///
/// # 契約
/// - 拒む: 上の様式でなければ `None`
/// - 後: WS_THICKFRAME があれば `Sizing`、無ければ `Fixed` @kani(user_from_point_frame)
#[flux_rs::spec(fn(u32) -> Option<Frame>)]
#[must_use]
pub const fn measured_frame(style: u32) -> Option<Frame> {
    if style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != 0 {
        return None;
    }
    Some(if style & WS_THICKFRAME != 0 { Frame::Sizing } else { Frame::Fixed })
}

/// 種類が `kind`、枠が `frame`、幅が `width` の測った枠のウィンドウの左上から `at` の点で、WindowFromPoint が手続きに尋ねるか。
///
/// # 契約
/// - 拒む: 上の縁 (大きさを変えられない枠の一番上の行の他) と、大きさを変えられない枠の題名の欄の左右 (アイコンとボタンと題名の並びで変わる) なら `None`
/// - 後: 題名の欄の内側 (大きさを変える枠では右へ 1 画素広い) では偽、題名の欄より下と、大きさを変えられない枠の一番上の行と、大きさを変える枠の題名の欄の左右では真 @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows) @kani(user_from_point_frame)
#[flux_rs::spec(fn(Frame, Bounds, i32, Point<i32>) -> Option<bool>)]
#[must_use]
pub const fn asks(kind: Frame, frame: Bounds, width: i32, at: Point<i32>) -> Option<bool> {
    let Point { x, y } = at;
    if y >= frame.top {
        return Some(true);
    }
    let inner = width.saturating_sub(frame.border);
    let right = match kind {
        Frame::Fixed => inner,
        Frame::Sizing => inner.saturating_add(1),
    };
    if y >= frame.border && x >= frame.border && x < right {
        return Some(false);
    }
    match kind {
        Frame::Fixed if y == 0 => Some(true),
        Frame::Sizing if y >= frame.border => Some(true),
        Frame::Fixed | Frame::Sizing => None,
    }
}

/// 枠が `frame`、大きさが `size` の測った枠のウィンドウの左上から `at` の、クライアントの外の点の WM_NCHITTEST の既定の答え。
///
/// # 契約
/// - 拒む: 一番上の行と、題名の欄より下の外側から 2 画素の他は `None` (縁の内側の答えは一様でない)
/// - 後: 一番上の行は HTCAPTION、題名の欄より下の外側から 2 画素は HTBORDER @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @kani(user_from_point_frame)
#[flux_rs::spec(fn(Bounds, Size<i32>, Point<i32>) -> Option<u32>)]
#[must_use]
pub const fn frame_hit(frame: Bounds, size: Size<i32>, at: Point<i32>) -> Option<u32> {
    let Point { x, y } = at;
    if y == 0 {
        return Some(HTCAPTION);
    }
    let outer = x < 2 || x >= size.width.saturating_sub(2) || y >= size.height.saturating_sub(2);
    if y >= frame.top && outer { Some(HTBORDER) } else { None }
}
