//! 枠 (クライアントの外) の点の当たりの規則。WindowFromPoint が手続きに尋ねるかと、WM_NCHITTEST の既定の答え。

pub mod answer;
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

/// 題名の欄と大きさの枠とシステムメニューのある子の WM_NCHITTEST で返す値 (winuser.h)。
const HTCLIENT: u32 = 1;
const HTSYSMENU: u32 = 3;
const HTVSCROLL: u32 = 7;
const HTLEFT: u32 = 10;
const HTRIGHT: u32 = 11;
const HTTOP: u32 = 12;
const HTTOPLEFT: u32 = 13;
const HTTOPRIGHT: u32 = 14;
const HTBOTTOM: u32 = 15;
const HTBOTTOMLEFT: u32 = 16;
const HTBOTTOMRIGHT: u32 = 17;
const HTCLOSE: u32 = 20;

/// 大きさの枠の幅と、題名の欄を含む上の縁の高さ (guest/childcaption.golden)。
const CHILD_BORDER: i32 = 8;
const CHILD_TOP: i32 = 31;
/// 上の角と下の角の、左の角の幅と右の角の幅。
const TOP_CORNERS: (i32, i32) = (19, 18);
const BOTTOM_CORNERS: (i32, i32) = (18, 17);
/// システムメニューと閉じるボタンの幅。
const SYSMENU_WIDTH: i32 = 19;
const CLOSE_WIDTH: i32 = 35;
/// 縦の棒の幅。
const BAR: i32 = 17;
/// 角とボタンが重ならない、測った規則を当てはめる最小の大きさ。
const LEAST: Size<i32> = Size { width: 70, height: 48 };

/// 題名の欄のある子の、縦の棒の有無。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// 縦の棒が無い。
    None,
    /// WS_VSCROLL。
    Vertical,
}

/// 題名の欄と大きさの枠とシステムメニューのある子 (大きさ `size`) の、左上から `at` の点の WM_NCHITTEST の答え。
///
/// # 契約
/// - 拒む: ウィンドウの外の点と、角とボタンが重なる小さいウィンドウは `None`
/// - 後: 枠は 8 画素で、上の角は左 19・右 18 画素、下の角は左 18・右 17 画素。題名の欄は y が 8 から 29 で、左に 19 画素のシステムメニュー、右に 35 画素の閉じるボタンがある。y が 30 の行は角の幅が左右の大きさの枠で、間は題名の欄。下はクライアントで、縦の棒は右の枠の内側の 17 画素 @test(a_captioned_child_answers_every_point) @test(sake::guests childcaption::the_default_host_matches_windows)
#[must_use]
pub fn child_hit(bar: Bar, size: Size<i32>, at: Point<i32>) -> Option<u32> {
    let Size { width, height } = size;
    let Point { x, y } = at;
    if width < LEAST.width || height < LEAST.height || x < 0 || y < 0 || x >= width || y >= height {
        return None;
    }
    let right = width.saturating_sub(CHILD_BORDER);
    let side = |corners: (i32, i32), left: u32, middle: u32, far: u32| {
        if x < corners.0 {
            left
        } else if x >= width.saturating_sub(corners.1) {
            far
        } else {
            middle
        }
    };
    if y >= height.saturating_sub(CHILD_BORDER) {
        return Some(side(BOTTOM_CORNERS, HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT));
    }
    if y < CHILD_BORDER {
        return Some(side(TOP_CORNERS, HTTOPLEFT, HTTOP, HTTOPRIGHT));
    }
    if y == CHILD_TOP.saturating_sub(1) {
        return Some(side(TOP_CORNERS, HTLEFT, HTCAPTION, HTRIGHT));
    }
    let edge = y == CHILD_BORDER;
    if x < CHILD_BORDER {
        return Some(if edge { HTTOPLEFT } else { HTLEFT });
    }
    if x >= right {
        return Some(if edge { HTTOPRIGHT } else { HTRIGHT });
    }
    if y >= CHILD_TOP {
        let barred = matches!(bar, Bar::Vertical) && x >= right.saturating_sub(BAR);
        return Some(if barred { HTVSCROLL } else { HTCLIENT });
    }
    Some(if x < CHILD_BORDER.saturating_add(SYSMENU_WIDTH) {
        HTSYSMENU
    } else if x >= right.saturating_sub(CLOSE_WIDTH) {
        HTCLOSE
    } else if edge {
        HTTOP
    } else {
        HTCAPTION
    })
}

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
