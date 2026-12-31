//! WindowFromPoint: 画面の点の下のウィンドウ。
//!
//! 点を含む、見えて使えるウィンドウを子孫から順に確かめ、呼んだスレッドのものには WM_NCHITTEST を尋ねる。HTTRANSPARENT と答えた
//! ものは飛ばして次を確かめる。

use kome::ThreadId;
use sake_core::end::Case;
use sake_geom::{Point, Rect, Size};
use sake_save::Save;
use sake_winapi::args::{Coord, Hwnd};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::ancestry::listed;
use crate::cases::User32Case;
use crate::hit::{Bounds, Frame, asks, measured_frame};
use crate::insets::Insets;
use crate::mapping::extent;
use crate::window::{DESKTOP, Family, Window};
use crate::windows::Windows;

#[cfg(test)]
mod tests;

/// WS_DISABLED。
const WS_DISABLED: u32 = 0x0800_0000;
/// 手続きが下のウィンドウへ通すと答える WM_NCHITTEST の値 (HTTRANSPARENT)。
const HTTRANSPARENT: u32 = u32::MAX;

/// 点のウィンドウを探すのに読む状態。
pub struct View<'a> {
    /// 画面の長方形。
    pub screen: Rect<i32>,
    /// 最上位のウィンドウの並び (前から)。
    pub stack: Vec<Hwnd>,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 縁が太くない、題名の欄のあるウィンドウの枠。実行ファイルの版の枠を測っていなければその理由。
    pub fixed: Result<Insets, User32Case>,
    /// 太い枠のウィンドウの枠。
    pub sizing: Insets,
}

/// 手続き `target` に点 `at` の WM_NCHITTEST を尋ねる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitTest {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 手続き。
    pub target: u32,
    /// 点の x。
    pub x: i32,
    /// 点の y。
    pub y: i32,
}

impl Ask for HitTest {
    type Reply = u32;
}

/// 尋ねた後に覚えておくこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asked {
    /// 尋ねたウィンドウ。
    pub hwnd: Hwnd,
    /// 点の x。
    pub x: i32,
    /// 点の y。
    pub y: i32,
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 歩み。
type Walk = Result<Step<HitTest, Asked>, Halt>;

/// クライアントの外の点を、手続きに尋ねるか。子は尋ねる。
fn window_asks(view: &View<'_>, window: &Window, pt: Point<i32>) -> Result<bool, Halt> {
    if window.client().contains(pt) || matches!(window.family, Family::Child { .. }) {
        return Ok(true);
    }
    let rect = window.window;
    let size: Size<i32> = extent(rect);
    let at = rect.to_client(pt);
    let Some(kind) = measured_frame(window.style) else {
        return Err(refused(User32Case::NcHitTestOnFrame));
    };
    let insets = match kind {
        Frame::Fixed => view.fixed.map_err(refused)?,
        Frame::Sizing => view.sizing,
    };
    asks(kind, Bounds { border: insets.border, top: insets.top }, size.width, at).ok_or(refused(User32Case::NcHitTestOnFrame))
}

/// 点 `pt` を含む `hwnd` とその子孫の、見えて使えるものを、当たりを確かめる順に `found` へ足す。子孫を親より先に、兄弟は前から。
/// 点を含まないか隠れたウィンドウと使えない子は、その子孫ごと足さない。
fn gather(windows: &Windows, hwnd: Hwnd, pt: Point<i32>, found: &mut Vec<Hwnd>) -> Result<(), User32Case> {
    let Some(window) = windows.get(&hwnd) else { return Ok(()) };
    if !window.visible() || !window.window.contains(pt) {
        return Ok(());
    }
    if window.style & WS_DISABLED != 0 {
        return if listed(window.family) { Err(User32Case::DisabledTopLevelHit) } else { Ok(()) };
    }
    for child in &window.children {
        gather(windows, *child, pt, found)?;
    }
    found.push(hwnd);
    Ok(())
}

/// 点 `pt` を、`passed` (透かしたウィンドウ) の後から確かめる。画面の外の点は NULL、当たるものが無ければデスクトップ。
fn search(view: &View<'_>, pt: Point<i32>, passed: Option<Hwnd>) -> Walk {
    if !view.screen.contains(pt) {
        return Ok(Step::Done(Answer::new(0)));
    }
    let mut found = Vec::new();
    for hwnd in view.stack.iter().filter(|hwnd| view.windows.get(hwnd).is_some_and(Window::visible)) {
        gather(view.windows, *hwnd, pt, &mut found).map_err(refused)?;
    }
    let mut rest = found.into_iter();
    if let Some(passed) = passed
        && !rest.any(|hwnd| hwnd == passed)
    {
        return Err(refused(User32Case::HitTransparent));
    }
    let Some(hwnd) = rest.next() else { return Ok(Step::Done(Answer::new(DESKTOP))) };
    let Some(window) = view.windows.get(&hwnd) else { return Ok(Step::Done(Answer::new(DESKTOP))) };
    if window.thread != view.thread || !window_asks(view, window, pt)? {
        return Ok(Step::Done(Answer::new(hwnd.0)));
    }
    Ok(Step::Ask(HitTest { hwnd, target: window.proc_addr, x: pt.x, y: pt.y }, Asked { hwnd, x: pt.x, y: pt.y }))
}

/// `WindowFromPoint(点)`。
pub struct WindowFromPoint;

impl Operation for WindowFromPoint {
    type Args = (Coord, Coord);
    type State<'a> = View<'a>;
    type Ask = HitTest;
    type Next = Asked;

    fn start(view: View<'_>, (x, y): (Coord, Coord)) -> Walk {
        search(&view, Point { x: x.0, y: y.0 }, None)
    }

    fn resume(view: View<'_>, asked: Asked, result: u32) -> Walk {
        if result == HTTRANSPARENT {
            return search(&view, Point { x: asked.x, y: asked.y }, Some(asked.hwnd));
        }
        Ok(Step::Done(Answer::new(asked.hwnd.0)))
    }
}
