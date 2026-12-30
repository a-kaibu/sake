//! 点の下の子のウィンドウ (user32 の `ChildWindowFromPoint`・`ChildWindowFromPointEx`・`RealChildWindowFromPoint`)。
//!
//! Windows 実機 (guest/winpoint.golden・guest/realpoint.golden) で測った規則:
//! - 点は親のクライアントの座標。親のクライアントの外なら 0、中なら点を含む最初の子 (Z 順の上から、子の子は見ない)、無ければ親。
//!   右と下の辺は含まない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0、他は最後のエラーを変えない。
//! - ChildWindowFromPointEx の旗は、CWP_SKIPINVISIBLE が WS_VISIBLE の無い子、CWP_SKIPDISABLED が WS_DISABLED の子、
//!   CWP_SKIPTRANSPARENT が WS_EX_TRANSPARENT の子を飛ばす。他のビットは見ない。ChildWindowFromPoint は旗が 0 と同じ。
//! - RealChildWindowFromPoint は WS_VISIBLE の無い子を飛ばし、枠のボタン (BS_GROUPBOX) を、点を含む他の子が無いときだけ答えにする
//!   (guest/dlgpoint.golden)。枠のボタンが重なれば Z 順の下のもの。
//! - どの関数も子の手続きへ何も送らない (WM_NCHITTEST に HTTRANSPARENT を返す子も答えになる)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Coord, Flags, Hwnd};
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;
use crate::mapping::translated;
use crate::stray::{Strays, missing};
use crate::styles::WS_DISABLED;
use crate::windows::Windows;

/// システムのコントロールのウィンドウを知る状態。
pub trait Controls {
    /// `hwnd` がシステムのコントロールか。
    fn is_control(&self, hwnd: Hwnd) -> bool;
    /// `hwnd` が枠のボタン (BS_GROUPBOX のシステムの Button。同じ様式のゲストのクラスは違う) か。
    fn is_group_box(&self, hwnd: Hwnd) -> bool;
}

/// 点の下の子の関数の状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// システムのコントロール。
    pub controls: &'a dyn Controls,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// デスクトップの長方形。
    pub desktop_rect: Rect<i32>,
}

/// CWP_SKIPINVISIBLE。
const SKIP_INVISIBLE: u32 = 1;
/// CWP_SKIPDISABLED。
const SKIP_DISABLED: u32 = 2;
/// CWP_SKIPTRANSPARENT。
const SKIP_TRANSPARENT: u32 = 4;
/// WS_EX_TRANSPARENT。
pub const WS_EX_TRANSPARENT: u32 = 0x20;

/// 旗 `flags` が、WS_VISIBLE の有無が `visible` で様式 `style`・拡張の様式 `ex_style` の子を飛ばすか。
///
/// # 契約
/// - 後: CWP_SKIPINVISIBLE と WS_VISIBLE の無い子、CWP_SKIPDISABLED と WS_DISABLED の子、CWP_SKIPTRANSPARENT と WS_EX_TRANSPARENT の子なら真 @kani(user_child_point_skips)
const fn skipped(flags: u32, visible: bool, style: u32, ex_style: u32) -> bool {
    (flags & SKIP_INVISIBLE != 0 && !visible)
        || (flags & SKIP_DISABLED != 0 && style & WS_DISABLED != 0)
        || (flags & SKIP_TRANSPARENT != 0 && ex_style & WS_EX_TRANSPARENT != 0)
}

/// 親 `parent` のクライアントの点 `at` の下の子 (旗 `flags` の飛ばす子の他) か親。
///
/// # 契約
/// - 拒む: 親が無いか、点が親のクライアントの外なら `None`
/// - 後: 点を含む、飛ばさない最初の子。`boxes` が [`Boxes::Last`] なら、枠のボタンは他の子が無いときだけ。どれも無ければ親 @test(children_are_found_by_point) @test(sake::guests winpoint::the_default_host_matches_windows) @test(sake::guests dlgpoint::the_default_host_matches_windows)
fn under(view: &View<'_>, parent: Hwnd, at: Point<i32>, (flags, boxes): (u32, Boxes)) -> Option<Hwnd> {
    let window = view.windows.get(&parent)?;
    let Point { x, y } = translated(Point { x: window.client().left, y: window.client().top }, at);
    if !window.client().contains(Point { x, y }) {
        return None;
    }
    let mut hits = window.children.iter().copied().filter(|child| {
        view.windows.get(child).is_some_and(|child| child.window.contains(Point { x, y }) && !skipped(flags, child.visible(), child.style, child.ex_style))
    });
    let mut hit = hits.next();
    while boxes == Boxes::Last && hit.is_some_and(|child| view.controls.is_group_box(child)) {
        let Some(next) = hits.next() else { break };
        hit = Some(next);
    }
    Some(hit.absent(Absent::NotFound, parent))
}

/// 枠のボタン (BS_GROUPBOX) の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boxes {
    /// 他の子と同じ。
    Counted,
    /// 点を含む他の子が無いときだけ、一番下のものを答えにする (RealChildWindowFromPoint)。
    Last,
}

/// 点の下の子の関数の答え。
///
/// # 契約
/// - 拒む: デスクトップの画面の中の点 (他のアプリのウィンドウで決まる) と、[`missing`] の拒むもの
/// - 後: [`under`] の子か親、点が親の外なら 0 (デスクトップの外も)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(children_are_found_by_point) @test(sake::guests winpoint::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
fn answer(view: &View<'_>, (parent, x, y): (Hwnd, Coord, Coord), how: (u32, Boxes)) -> Result<Answer, Halt> {
    let at = Point { x: x.0, y: y.0 };
    if parent == view.desktop {
        if view.desktop_rect.contains(at) {
            return Err(Halt::Refused(Case::from(User32Case::PointOnDesktop)));
        }
        return Ok(Answer::new(0));
    }
    if view.windows.get(&parent).is_none() {
        return missing(&view.strays, parent, 0);
    }
    Ok(Answer::new(under(view, parent, at, how).map(|hwnd| hwnd.0).absent(Absent::NotFound, 0)))
}

/// `ChildWindowFromPoint`。
///
/// # Errors
///
/// [`answer`] の拒むもの。
///
/// # 契約
/// - 後: どの子も飛ばさない [`answer`] @test(children_are_found_by_point) @test(sake::guests winpoint::the_default_host_matches_windows)
pub fn child_window_from_point(view: View<'_>, at: (Hwnd, Coord, Coord)) -> Result<Answer, Halt> {
    answer(&view, at, (0, Boxes::Counted))
}

/// `ChildWindowFromPointEx`。
///
/// # Errors
///
/// [`answer`] の拒むもの。
///
/// # 契約
/// - 後: 渡した旗の子を飛ばす [`answer`] @test(children_are_found_by_point) @test(sake::guests winpoint::the_default_host_matches_windows)
pub fn child_window_from_point_ex(view: View<'_>, (parent, x, y, flags): (Hwnd, Coord, Coord, Flags)) -> Result<Answer, Halt> {
    answer(&view, (parent, x, y), (flags.0, Boxes::Counted))
}

/// `RealChildWindowFromPoint`。
///
/// # Errors
///
/// [`answer`] の拒むもの。
///
/// # 契約
/// - 後: WS_VISIBLE の無い子を飛ばし、枠のボタンを後回しにする [`answer`] @test(children_are_found_by_point) @test(sake::guests winpoint::the_default_host_matches_windows) @test(sake::guests realpoint::the_default_host_matches_windows)
pub fn real_child_window_from_point(view: View<'_>, at: (Hwnd, Coord, Coord)) -> Result<Answer, Halt> {
    answer(&view, at, (SKIP_INVISIBLE, Boxes::Last))
}
