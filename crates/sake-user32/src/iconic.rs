//! 最小化と、元に戻すこと: ShowWindow の SW_MINIMIZE・SW_SHOWMINIMIZED・SW_SHOWMINNOACTIVE・SW_RESTORE・SW_SHOWNORMAL と、
//! OpenIcon・CloseWindow・GetWindowPlacement。
//!
//! Windows 実機 (guest/minimize.golden) の順。最小化: フォーカスを外し、WM_WINDOWPOSCHANGING (画面の外の (-32000, -32000) に 160x28。既定の
//! 処理が WM_GETMINMAXINFO を送るが、その範囲には収めない)、WM_NCCALCSIZE (1。既定の処理の答えは左上の空のクライアント)、
//! WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE と WM_SIZE (SIZE_MINIMIZED) を送る)。SW_MINIMIZE は続けて非活性にし、前面は他のアプリへ移る。
//! 他の二つと CloseWindow は、フォーカスの無い活性のウィンドウのまま残す。
//!
//! 元に戻す: WM_QUERYOPEN、WM_WINDOWPOSCHANGING (前の長方形)、WM_NCCALCSIZE (1)、活性でなければ活性化、ウィンドウと見える子の WM_NCPAINT と
//! WM_ERASEBKGND、WM_WINDOWPOSCHANGED、活性だったならフォーカス、WM_ACTIVATE (1)。描き直しは WM_PAINT で届く。

#[cfg(test)]
mod tests;

use crate::seq::Words;
use sake_num::{Absent, OrAbsent};
use sake_geom::Point;
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake_save::Save;

use crate::accel::WS_MINIMIZE;
use crate::api::{own_window_or_fail, window_or_fail};
use crate::cases::User32Case;
use crate::family;
use crate::frame::{WS_CLIPCHILDREN, captioned};
use crate::input::api::{OTHER_APP_WINDOW, WAS_VISIBLE, WM_ERASEBKGND, WM_NCPAINT};
use crate::input::{self, Focused, OTHER_APP_THREAD, Place, WM_ACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, deactivation_steps};
use crate::place::WM_NCCALCSIZE;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, Rect, User};

/// 最小化と、置き場所の関数。
pub static APIS: [Api; 3] = [
    row!(User32, "OpenIcon", open_icon),
    row!(User32, "CloseWindow", close_window),
    row!(User32, "GetWindowPlacement", portable get_window_placement),
];

/// SW_SHOWNORMAL・SW_SHOWMINIMIZED・SW_SHOW・SW_MINIMIZE・SW_SHOWMINNOACTIVE・SW_RESTORE。
const SW_SHOWNORMAL: u32 = 1;
const SW_SHOWMINIMIZED: u32 = 2;
const SW_SHOW: u32 = 5;
const SW_MINIMIZE: u32 = 6;
const SW_SHOWMINNOACTIVE: u32 = 7;
const SW_RESTORE: u32 = 9;
/// WM_QUERYOPEN。
pub(crate) const WM_QUERYOPEN: u32 = 0x0013;
/// 最小化したウィンドウの左上 (横も縦も)。
const OUTSIDE: i32 = -32000;
/// 最小化したウィンドウの長方形 (160x28)。
const PARKED: Rect = Rect { left: OUTSIDE, top: OUTSIDE, right: OUTSIDE + 160, bottom: OUTSIDE + 28 };
/// SWP_FRAMECHANGED と SWP_NOCOPYBITS と、最小化と元に戻すことを知らせる名前の無い旗。
const SWP_STATE: u32 = 0x8120;
/// SWP_NOZORDER・SWP_NOACTIVATE・SWP_SHOWWINDOW。
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
/// WM_NCCALCSIZE の WINDOWPOS の旗に足るもの。
const SWP_CALC: u32 = seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
/// WINDOWPLACEMENT の長さ。
const PLACEMENT_LEN: u32 = 44;

/// 最小化で Z 順を変えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Order {
    /// 一番後ろへ下げる (SW_MINIMIZE・SW_SHOWMINNOACTIVE)。
    #[save(1)]
    Lowered,
    /// 変えない (SW_SHOWMINIMIZED・CloseWindow)。
    #[save(2)]
    Kept,
}

/// 最小化の後の活性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    /// 非活性にする (SW_MINIMIZE)。
    Inactive,
    /// フォーカスの無い活性のウィンドウのまま残す。
    Active,
}

/// 表示の指定がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// 最小化する。
    Minimize(Order, After),
    /// 元に戻す。
    Restore,
    /// もう最小化してあるので、何も送らない。
    Already,
}

/// 最小化にかかわる見えるウィンドウへの表示の指定 `command` がすること。かかわらなければ `None`。
const fn act(minimized: bool, command: u32) -> Result<Option<Act>, User32Case> {
    match (minimized, command) {
        (false, SW_MINIMIZE) => Ok(Some(Act::Minimize(Order::Lowered, After::Inactive))),
        (false, SW_SHOWMINNOACTIVE) => Ok(Some(Act::Minimize(Order::Lowered, After::Active))),
        (false, SW_SHOWMINIMIZED) => Ok(Some(Act::Minimize(Order::Kept, After::Active))),
        (false, _) => Ok(None),
        (true, SW_MINIMIZE | SW_SHOW) => Ok(Some(Act::Already)),
        (true, SW_RESTORE | SW_SHOWNORMAL) => Ok(Some(Act::Restore)),
        (true, _) => Err(User32Case::MinimizedWindow),
    }
}

/// 最小化か元に戻す列の WINDOWPOS の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Flags {
    /// WM_WINDOWPOSCHANGING。
    changing: u32,
    /// WM_NCCALCSIZE。
    calc: u32,
    /// WM_WINDOWPOSCHANGED。
    changed: u32,
}

/// 最小化する列の旗。
const fn minimize_flags(order: Order) -> Flags {
    let (asked, done) = match order {
        Order::Lowered => (SWP_NOACTIVATE, SWP_NOACTIVATE),
        Order::Kept => (0, SWP_NOZORDER),
    };
    Flags { changing: SWP_STATE | SWP_SHOWWINDOW | asked, calc: SWP_STATE | SWP_CALC | done, changed: SWP_STATE | done }
}

/// `order` で最小化したウィンドウを元に戻す列の旗。
const fn restore_flags(order: Order) -> Flags {
    let done = match order {
        Order::Lowered => 0,
        Order::Kept => SWP_NOZORDER,
    };
    Flags { changing: SWP_STATE, calc: SWP_STATE | SWP_CALC | done, changed: SWP_STATE | done }
}

/// 最小化したことのあるウィンドウの控え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Parked {
    /// 最小化してある。
    #[save(1)]
    Minimized {
        /// 最小化する前の長方形。
        #[save(1)]
        normal: Rect,
        /// Z 順を変えたか。
        #[save(2)]
        order: Order,
    },
    /// 元に戻した。
    #[save(2)]
    Restored,
}

/// 最小化したことのあるウィンドウ。元に戻しても、壊すまで覚える (GetWindowPlacement の答えが変わる)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Iconics(BTreeMap<Hwnd, Parked>);

impl Iconics {
    /// ウィンドウ `hwnd` を最小化してあるか。
    pub(crate) fn minimized(&self, hwnd: Hwnd) -> bool {
        matches!(self.0.get(&hwnd), Some(Parked::Minimized { .. }))
    }

    /// 最小化してあるウィンドウ (番号の小さいものから)。利用者が戻せる形は見える最上位が一つだけ ([`measured`])。
    pub(crate) fn first_minimized(&self) -> Option<Hwnd> {
        self.0.iter().find_map(|(hwnd, parked)| matches!(parked, Parked::Minimized { .. }).then_some(*hwnd))
    }

    /// 壊したウィンドウを忘れる。
    pub(crate) fn forget(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }
}

impl User {
    /// 最小化したウィンドウ `hwnd` への、最小化している間を測っていない呼び出し `api` を止める。
    pub(crate) fn refuse_minimized(&self, api: &'static str, hwnd: Hwnd) -> Result<(), End> {
        if self.iconics.minimized(hwnd) { Err(unsupported(api, User32Case::MinimizedWindow)) } else { Ok(()) }
    }
}

/// ウィンドウ `hwnd` を最小化したものにし、画面の外を移す先にする (メッセージは送らない)。描くクライアントの無くなるウィンドウと子孫の
/// 更新の領域は空になる。
pub(crate) fn park(user: &mut User, hwnd: Hwnd, order: Order) -> Result<(), End> {
    let window = user.windows.get_mut(hwnd).ok_or(state("最小化するウィンドウが無い"))?;
    window.style |= WS_MINIMIZE;
    let normal = window.window;
    user.iconics.0.insert(hwnd, Parked::Minimized { normal, order });
    user.placing.insert(hwnd, PARKED);
    for target in core::iter::once(hwnd).chain(family::descendants(user, hwnd)) {
        if let Some(window) = user.windows.get_mut(target) {
            window.update.take();
            window.erase = false;
        }
    }
    Ok(())
}

/// 最小化したウィンドウ `hwnd` を元に戻したものにし、最小化する前の長方形を移す先にする (メッセージは送らない)。
pub(crate) fn unpark(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let Some(Parked::Minimized { normal, .. }) = user.iconics.0.insert(hwnd, Parked::Restored) else {
        return Err(state("元に戻すウィンドウを最小化していない"));
    };
    let window = user.windows.get_mut(hwnd).ok_or(state("元に戻すウィンドウが無い"))?;
    window.style &= !WS_MINIMIZE;
    user.placing.insert(hwnd, normal);
    Ok(())
}

/// ShowWindow の `command` が見えるウィンドウ `hwnd` を最小化するか、最小化したウィンドウへのものなら、その答え。他は `None`。
pub(crate) fn show(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, command: u32) -> Result<Option<Reply>, End> {
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("見せるウィンドウが無い"))?;
    let minimized = user.iconics.minimized(hwnd);
    if !window.visible() {
        return if minimized { Err(unsupported(api, User32Case::MinimizedWindow)) } else { Ok(None) };
    }
    Ok(match act(minimized, command).map_err(|case| unsupported(api, case))? {
        None => None,
        Some(Act::Already) => Some(Reply::Return(WAS_VISIBLE)),
        // ShowWindow で最小化した後の最後のエラーは 0 になる (guest/showcmds.golden)。CloseWindow は変えない。
        Some(Act::Minimize(order, after)) => Some(minimize(ctx, api, hwnd, (order, after), (WAS_VISIBLE, Some(Step::Succeed)))?),
        Some(Act::Restore) => Some(restore(ctx, api, hwnd, WAS_VISIBLE)?),
    })
}

/// ウィンドウ `hwnd` を最小化する列を始める。送り終えた答えは `answer`。
fn minimize(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, (order, after): (Order, After), (answer, first): (u32, Option<Step>)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let user = ctx.dll();
    let focused = user.queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd);
    if !focused || user.desktop.activation.foreground() != Some(hwnd) || user.desktop.capture.is_some() || !measured(user, hwnd) {
        return Err(unsupported(api, User32Case::MinimizeOtherForm));
    }
    let mut steps: Vec<Step> = first.into_iter().collect();
    steps.extend([Step::Unfocus, Step::Effect(Effect::Park { hwnd, order })]);
    steps.extend(moved_steps(hwnd, PARKED, minimize_flags(order)));
    if after == After::Inactive {
        steps.push(Step::Effect(Effect::Deactivate));
        steps.extend(deactivation_steps(hwnd, OTHER_APP_THREAD));
    }
    steps.push(Step::Effect(Effect::Arranged));
    seq::run(ctx, thread, steps, Done::Value(answer))
}

/// 最小化したウィンドウ `hwnd` を元に戻す列を始める。送り終えた答えは `answer`。
pub(crate) fn restore(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, answer: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    let era = crate::frame::era(api, ctx.core())?;
    let user = ctx.dll();
    let active = user.desktop.activation.foreground() == Some(hwnd);
    if !(active || user.desktop.activation.other_app_front()) || !measured(user, hwnd) {
        return Err(unsupported(api, User32Case::RestoreOtherForm));
    }
    let Some(Parked::Minimized { normal, order }) = user.iconics.0.get(&hwnd).copied() else {
        return Err(state("元に戻すウィンドウを最小化していない"));
    };
    let [changing, calc, changed] = moved_steps(hwnd, normal, restore_flags(order));
    let mut steps = vec![
        Step::Send(Send { hwnd, message: WM_QUERYOPEN, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Opens }),
        Step::Effect(Effect::Unpark(hwnd)),
        changing,
        calc,
        Step::Effect(Effect::Invalidate(hwnd)),
    ];
    if !active {
        steps.extend(input::activated_steps(hwnd, Place::Front, Focused::BeforePaint));
    }
    let window = user.window(hwnd.0).ok_or(state("元に戻すウィンドウが無い"))?;
    let client = crate::frame::restored_insets(api, era, window)?.client(normal);
    let visible = children_inside(user, hwnd, client)?;
    for target in core::iter::once(hwnd).chain(visible) {
        steps.extend([
            Step::Effect(Effect::Framed(target)),
            Step::Send(Send { hwnd: target, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(target) }),
            Step::Send(Send { hwnd: target, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(target) }),
        ]);
    }
    steps.push(changed);
    if active {
        steps.push(Step::FocusIfNone(hwnd));
    }
    steps.extend([Step::Send(Send::values(hwnd, Words { message: WM_ACTIVATE, wparam: 1, lparam: 0 })), Step::Effect(Effect::Arranged)]);
    seq::run(ctx, thread, steps, Done::Value(answer))
}

/// ウィンドウ `hwnd` を `rect` へ移す WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED。後ろの窓は他のアプリのウィンドウ。
const fn moved_steps(hwnd: Hwnd, rect: Rect, flags: Flags) -> [Step; 3] {
    let after = OTHER_APP_WINDOW;
    let pos = WindowPos { hwnd, after, rect: seq::position(rect), flags: flags.changing };
    [
        Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(pos), check: Check::Nothing }),
        Step::Send(Send { hwnd, message: WM_NCCALCSIZE, wparam: Param::Value(1), lparam: Param::CalcSize { hwnd, after, flags: flags.calc }, check: Check::CalcSize(hwnd) }),
        Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: Param::Placed { hwnd, after, flags: flags.changed }, check: Check::Nothing }),
    ]
}

/// 最小化したウィンドウ `hwnd` を、クライアントが `client` のウィンドウへ戻したときに、そこに重なる WS_VISIBLE の直の子 (重ならない子は
/// 描かない。guest/minimize.golden の child.restore)。子は最小化したクライアントと共に動く。
fn children_inside(user: &User, hwnd: Hwnd, client: Rect) -> Result<Vec<Hwnd>, End> {
    let parked = user.window(hwnd.0).ok_or(state("元に戻すウィンドウが無い"))?.client();
    let mut inside = Vec::new();
    for child in shown_children(user, hwnd) {
        let rect = user.window(child.0).ok_or(state("子が無い"))?.window;
        let rect = rect.wrapped(Point { x: client.left.wrapping_sub(parked.left), y: client.top.wrapping_sub(parked.top) });
        if rect.left < client.right && rect.top < client.bottom && rect.right > client.left && rect.bottom > client.top {
            inside.push(child);
        }
    }
    Ok(inside)
}

/// ウィンドウ `hwnd` の、WS_VISIBLE の直の子 (Z 順の上から)。
fn shown_children(user: &User, hwnd: Hwnd) -> Vec<Hwnd> {
    let children = user.window(hwnd.0).map(|window| window.children.as_slice()).absent(Absent::NotFound, &[]);
    children.iter().copied().filter(|child| user.window(child.0).is_some_and(super::Window::visible)).collect()
}

/// 最小化と元に戻すことを Windows で測った形か: 大きさのある題名の欄つきの、メニューの無い、持ち主の無い見えるウィンドウで、他に見える最上位の
/// ウィンドウも持ち主にしたウィンドウも無く、見える子は WS_CLIPCHILDREN の中の、見える子の無い一つまで。
fn measured(user: &User, hwnd: Hwnd) -> bool {
    let Some(window) = user.window(hwnd.0) else { return false };
    let children = shown_children(user, hwnd);
    let nested = children.iter().any(|child| !shown_children(user, *child).is_empty());
    let alone = !user.windows.iter().any(|(other, entry)| *other != hwnd && entry.visible() && family::listed(entry.family));
    window.visible()
        && window.family == family::Family::Top
        && captioned(window.style)
        && window.menu.is_none()
        && !window.size_pending
        && alone
        && family::owned(user, hwnd).is_none()
        && !nested
        && children.len() <= usize::from(window.style & WS_CLIPCHILDREN != 0)
}

/// 最小化したウィンドウを SW_RESTORE と同じ列で元に戻す。最小化していなければ何も送らない。
fn open_icon(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    const API: &str = "OpenIcon";
    if let Err(reply) = own_window_or_fail(ctx, API, hwnd.0)? {
        return Ok(reply);
    }
    let window = ctx.dll().window(hwnd.0).ok_or(state("元に戻すウィンドウが無い"))?;
    if !window.visible() {
        return Err(unsupported(API, User32Case::RestoreOtherForm));
    }
    if ctx.dll().iconics.minimized(hwnd) { restore(ctx, API, hwnd, TRUE) } else { Ok(Reply::Return(TRUE)) }
}

/// SW_SHOWMINIMIZED と同じ列で最小化する。
fn close_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    const API: &str = "CloseWindow";
    if let Err(reply) = own_window_or_fail(ctx, API, hwnd.0)? {
        return Ok(reply);
    }
    ctx.dll().refuse_minimized(API, hwnd)?;
    minimize(ctx, API, hwnd, (Order::Kept, After::Active), (TRUE, None))
}

fn get_window_placement(ctx: &mut Ctx<'_, '_, User>, (hwnd, out): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "GetWindowPlacement";
    let window = match window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) if !window.visible() || !family::listed(window.family) => return Err(unsupported(API, User32Case::PlacementOtherWindow)),
        Ok(window) if window.style & crate::frame::WS_MAXIMIZE != 0 => return Err(unsupported(API, User32Case::ZoomedPlacement)),
        Ok(window) => window.window,
        Err(reply) => return Ok(reply),
    };
    if !matches!(ctx.read_or_raise::<[u32; 1]>(out)?, Ok([PLACEMENT_LEN])) {
        return Err(unsupported(API, User32Case::PlacementShape));
    }
    let words = placement(ctx.dll().iconics.0.get(&hwnd).copied(), window);
    if ctx.write_or_raise(out, &sake::guest::le_bytes(&words))?.is_err() {
        return Err(unsupported(API, User32Case::PlacementShape));
    }
    Ok(Reply::Return(TRUE))
}

/// 控え `parked` と今の長方形 `window` からの、WINDOWPLACEMENT の 11 語。ptMinPosition は、一度でも最小化していれば画面の外を指す。
const fn placement(parked: Option<Parked>, window: Rect) -> [u32; 11] {
    let (show, least, normal) = match parked {
        Some(Parked::Minimized { normal, .. }) => (SW_SHOWMINIMIZED, OUTSIDE, normal),
        Some(Parked::Restored) => (SW_SHOWNORMAL, OUTSIDE, window),
        None => (SW_SHOWNORMAL, -1, window),
    };
    let least = least.cast_unsigned();
    let Rect { left, top, right, bottom } = normal;
    [PLACEMENT_LEN, 0, show, least, least, u32::MAX, u32::MAX, left.cast_unsigned(), top.cast_unsigned(), right.cast_unsigned(), bottom.cast_unsigned()]
}
