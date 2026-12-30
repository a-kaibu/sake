//! 前面にいるアプリの最上位のウィンドウを ShowWindow の SW_HIDE・SW_SHOWNOACTIVATE・SW_SHOW・SW_SHOWNA で見せるか隠すときの決まり。
//!
//! 全て Windows 実機 (guest/showhide.golden) で測った。
//! - SW_SHOWNOACTIVATE と SW_HIDE は重なりの順を変えず、そのウィンドウだけへ知らせる。
//! - SW_SHOWNA は持ち主の組ごと先頭へ動かす (HWND_TOP と違い、活性のウィンドウも越える)。順が変われば組の全てへ
//!   WM_WINDOWPOSCHANGED を送り、変わらなければ隠れていたウィンドウだけへ SWP_NOZORDER を付けて送る。
//! - 見えるウィンドウへの SW_SHOWNA は、順が変わらなければ WM_WINDOWPOSCHANGING だけを送る。
//! - 隠れたウィンドウへの SW_SHOW は組ごと先頭へ動かして活性にする。既定の IME のウィンドウが組の間にあれば、そのすぐ下の
//!   ウィンドウから見た後ろの窓はゲストの窓でなく、順が変わらなくても見せるウィンドウの WM_WINDOWPOSCHANGED に SWP_NOZORDER が
//!   付かない。
//! - 活性のウィンドウを隠すと、順は変えずに隠してから、順で隠すウィンドウの次 (後ろが尽きれば前から) の、持ち主の無い見える
//!   ウィンドウを組ごと先頭へ動かして活性にする (guest/showactive.golden)。隠すウィンドウの組が先頭になければ、隠す前に
//!   先頭へ動かす (次に活性にするウィンドウは動かす前の順で決まる)。先頭にあれば WM_WINDOWPOSCHANGED に SWP_NOZORDER が付く。

#[cfg(test)]
mod tests;

use crate::dialog::end::OTHER_APP_WINDOW;
use sake_winapi::args::Hwnd;
use crate::restack::{self, Unmeasured};

/// ShowWindow の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// SW_HIDE。
    Hide,
    /// SW_SHOWNOACTIVATE。
    NoActivate,
    /// SW_SHOW。
    Activate,
    /// SW_SHOWNA。
    Raise,
}

/// WINDOWPOS の後ろの窓。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind<W> {
    /// 並びを指定しない (NULL)。
    Unset,
    /// ゲストの窓でないもの (他のアプリか IME のウィンドウ)。
    Foreign,
    /// HWND_BOTTOM。
    Bottom,
    /// 自分のウィンドウ。
    Window(W),
}

/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;

impl Behind<Hwnd> {
    /// WINDOWPOS に書く後ろの窓の語。
    ///
    /// # 契約
    /// - 後: 指定なしは 0、ゲストの窓でないものは [`OTHER_APP_WINDOW`]、HWND_BOTTOM は 1、窓はそのハンドル @test(sake::guests wizshow::the_default_host_matches_windows)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Self::Unset => 0,
            Self::Foreign => OTHER_APP_WINDOW,
            Self::Bottom => HWND_BOTTOM,
            Self::Window(window) => window.0,
        }
    }
}

/// 一つのウィンドウへ知らせること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Told<W> {
    /// ウィンドウ。
    pub window: W,
    /// WINDOWPOS の後ろの窓。
    pub behind: Behind<W>,
    /// WINDOWPOS の旗。
    pub flags: u32,
}

/// 呼び出しがすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan<W> {
    /// WM_WINDOWPOSCHANGING を送るウィンドウ (送る順)。
    pub changing: Vec<Told<W>>,
    /// 重なりの順で組ごと先頭へ動かす。
    pub raise: bool,
    /// WM_NCPAINT と WM_ERASEBKGND を送るウィンドウ (送る順)。
    pub paint: Vec<W>,
    /// WM_WINDOWPOSCHANGED を送るウィンドウ (送る順)。
    pub changed: Vec<Told<W>>,
    /// 続けて活性を移す先。
    pub handoff: Option<Handoff<W>>,
}

/// 活性を移すこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handoff<W> {
    /// 失うウィンドウ。
    pub from: W,
    /// 得るウィンドウ。
    pub to: W,
    /// 活性にするときの WM_WINDOWPOSCHANGING (送る順)。
    pub changing: Vec<Told<W>>,
    /// 得るウィンドウの組を先頭へ動かす。
    pub raise: bool,
    /// 得るウィンドウの WM_NCPAINT と WM_ERASEBKGND を送るウィンドウ。
    pub paint: Vec<W>,
    /// 得るウィンドウの組の WM_WINDOWPOSCHANGED (送る順)。
    pub changed: Vec<Told<W>>,
}

/// 呼び出しの前の様子。
#[derive(Clone, Copy, Debug)]
pub struct Desk<'a, W> {
    /// 最上位のウィンドウの順 (前から)。
    pub order: &'a [W],
    /// 見えるウィンドウ。
    pub visible: &'a [W],
    /// 活性のウィンドウ。
    pub active: Option<W>,
    /// 既定の IME のウィンドウがすぐ上にいるウィンドウ。
    pub ime_host: Option<W>,
}

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const STILL: u32 = 0x0013;
/// [`STILL`] | SWP_SHOWWINDOW。
const SHOW: u32 = 0x0053;
/// [`SHOW`] | SWP_NOZORDER。
const SHOW_IN_PLACE: u32 = 0x0057;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW。
const HIDE: u32 = 0x0097;
/// SWP_NOSIZE | SWP_NOMOVE。
const BRING: u32 = 0x0003;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW。
const SHOW_ACTIVE: u32 = 0x0043;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_HIDEWINDOW。
const HIDE_ACTIVE: u32 = 0x0083;
/// WM_WINDOWPOSCHANGED の旗に足す SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE。
const NO_CLIENT: u32 = 0x1800;
/// 見せるか隠したウィンドウの WM_WINDOWPOSCHANGED に足す、公開されていない旗。
const STATE_CHANGED: u32 = 0x1000_0000;
/// 持ち主の無いウィンドウを隠したときに更に足す旗。
const HIDDEN_UNOWNED: u32 = 0x2000_0000;
/// 見せる組の、他のウィンドウの WM_WINDOWPOSCHANGED の旗に足す SWP_NOREDRAW。
const NO_REDRAW: u32 = 0x0008;
/// SWP_NOZORDER。
const NO_ORDER: u32 = 0x0004;

/// `order` で `members` を前にした並び。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
fn raised<W: Copy + PartialEq>(order: &[W], members: &[W]) -> Vec<W> {
    let mut raised = members.to_vec();
    raised.extend_from_slice(&restack::without(order, members));
    raised
}

/// 並び `order` の中の `window` について知らせること。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
fn told<W: Copy + PartialEq>(order: &[W], window: W, flags: u32) -> Told<W> {
    let mut behind = Behind::Foreign;
    for other in order {
        if *other == window {
            break;
        }
        behind = Behind::Window(*other);
    }
    Told { window, behind, flags }
}

/// `members` の順に、`order` の中の後ろの窓と旗を作る。旗は `target` が `own`、他は `others`。
pub(crate) fn told_all<W: Copy + PartialEq>(order: &[W], members: &[W], target: W, own: u32, others: u32) -> Vec<Told<W>> {
    let mut all = Vec::new();
    for window in members {
        all.push(told(order, *window, if *window == target { own } else { others }));
    }
    all
}

/// `told` のうち、すぐ上に既定の IME のウィンドウがいるものの後ろの窓を、ゲストの窓でないものにする。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
fn under_ime<W: Copy + PartialEq>(told: &mut [Told<W>], host: W) {
    for one in told {
        if one.window == host {
            one.behind = Behind::Foreign;
        }
    }
}

/// 活性の `target` を隠したあと、順で次の見えるウィンドウを活性にすること。
///
/// # Errors
/// 移す先が無いか、持ち主の見える持たれるウィンドウを隠すか、移す先の組の順が変わらないなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
fn successor<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, owner: &impl Fn(W) -> Option<W>) -> Result<Handoff<W>, Unmeasured> {
    if owner(target).is_some_and(|owner| desk.visible.contains(&owner)) {
        return Err(Unmeasured::GroupBehindWindow);
    }
    // 順で `target` の後ろから、尽きれば先頭から探す。
    let mut ahead = None;
    let mut behind = None;
    let mut passed = false;
    for window in desk.order {
        if *window == target {
            passed = true;
        } else if desk.visible.contains(window) && owner(*window).is_none() {
            let slot = if passed { &mut behind } else { &mut ahead };
            if slot.is_none() {
                *slot = Some(*window);
            }
        }
    }
    if !passed {
        return Err(Unmeasured::Unlisted);
    }
    let next = match behind {
        Some(next) => next,
        None => ahead.ok_or(Unmeasured::Unlisted)?,
    };
    let members = restack::group(desk.order, next, owner)?;
    let order = raised(desk.order, &members);
    if order == desk.order {
        return Err(Unmeasured::GroupBehindWindow);
    }
    Ok(Handoff {
        from: target,
        to: next,
        changing: told_all(&order, &members, next, BRING, STILL),
        raise: true,
        paint: vec![next],
        changed: told_all(&order, &members, next, BRING | NO_CLIENT, STILL | NO_CLIENT | NO_REDRAW),
    })
}

/// `members` のうち `target` の他の見えるウィンドウの数。
fn seen_others<W: Copy + PartialEq>(desk: Desk<'_, W>, members: &[W], target: W) -> usize {
    let mut seen = 0usize;
    for window in members {
        if *window != target && desk.visible.contains(window) {
            seen = seen.saturating_add(1);
        }
    }
    seen
}

/// 既定の IME のウィンドウが、`members` の一番前でないウィンドウのすぐ上にいるなら、そのウィンドウ。
fn between<W: Copy + PartialEq>(host: Option<W>, members: &[W]) -> Option<W> {
    match host {
        Some(host) if members.contains(&host) && members.first() != Some(&host) => Some(host),
        Some(_) | None => None,
    }
}

/// `target` を `command` で見せるか隠すことの全て。`owner` は持ち主を返す。隠れたウィンドウを隠すことと、見えるウィンドウへの
/// SW_SHOWNOACTIVATE は何も知らせない。
///
/// # Errors
/// 測っていない組み合わせ (持ち主の組に見えるものがあるまま順の変わる隠れたウィンドウを見せる、見える組の一部だけが見える、
/// 活性のウィンドウが無いまま SW_SHOW で見せる、見えて活性でないウィンドウへの SW_SHOW、活性のウィンドウを隠す
/// [`successor`] の拒む形) なら
/// [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub fn plan<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, command: Command, owner: impl Fn(W) -> Option<W>) -> Result<Plan<W>, Unmeasured> {
    if !desk.order.contains(&target) {
        return Err(Unmeasured::Unlisted);
    }
    let shown = desk.visible.contains(&target);
    let active = desk.active == Some(target);
    let mut plan = Plan { changing: Vec::new(), raise: false, paint: Vec::new(), changed: Vec::new(), handoff: None };
    let one = |behind, flags| Told { window: target, behind, flags };
    match command {
        Command::Hide if shown && active => {
            let unowned = if owner(target).is_none() { HIDDEN_UNOWNED } else { 0 };
            let members = restack::group(desk.order, target, &owner)?;
            plan.changing = told_all(&members, &members, target, HIDE_ACTIVE, STILL);
            plan.raise = !desk.order.starts_with(&members);
            let kept = if plan.raise { 0 } else { NO_ORDER };
            plan.changed.push(told(&members, target, HIDE_ACTIVE | NO_CLIENT | kept | unowned));
            plan.handoff = Some(successor(desk, target, &owner)?);
        }
        Command::Hide if shown => {
            let unowned = if owner(target).is_none() { HIDDEN_UNOWNED } else { 0 };
            plan.changing.push(one(Behind::Unset, HIDE));
            plan.changed.push(one(Behind::Unset, HIDE | NO_CLIENT | unowned));
        }
        Command::NoActivate if !shown => {
            plan.changing.push(one(Behind::Unset, SHOW_IN_PLACE));
            plan.paint.push(target);
            plan.changed.push(one(Behind::Unset, SHOW_IN_PLACE | NO_CLIENT | STATE_CHANGED));
        }
        Command::Activate if !shown => {
            let from = match desk.active {
                Some(from) if !active => from,
                Some(_) | None => return Err(Unmeasured::Unlisted),
            };
            let members = restack::group(desk.order, target, &owner)?;
            let order = raised(desk.order, &members);
            let moved = order != desk.order;
            if moved && seen_others(desk, &members, target) != 0 {
                return Err(Unmeasured::GroupBehindWindow);
            }
            plan.raise = moved;
            plan.changing = told_all(&order, &members, target, SHOW_ACTIVE, STILL);
            // 活性にする段の 2 回目の WM_WINDOWPOSCHANGING は組の全てへ。
            let mut again = told_all(&order, &members, target, BRING, STILL);
            let hosted = between(desk.ime_host, &members);
            if let Some(host) = hosted {
                under_ime(&mut plan.changing, host);
                under_ime(&mut again, host);
            }
            plan.handoff = Some(Handoff { from, to: target, changing: again, raise: false, paint: Vec::new(), changed: Vec::new() });
            plan.paint.push(target);
            let shown_flags = SHOW_ACTIVE | NO_CLIENT | STATE_CHANGED;
            if moved {
                plan.changed = told_all(&order, &members, target, shown_flags, STILL | NO_CLIENT | NO_REDRAW);
            } else {
                let kept = if hosted.is_some() { 0 } else { NO_ORDER };
                plan.changed.push(told(&order, target, shown_flags | kept));
            }
        }
        Command::Activate if active => {}
        Command::Activate => return Err(Unmeasured::Unlisted),
        Command::Hide | Command::NoActivate => {}
        Command::Raise => {
            let members = restack::group(desk.order, target, &owner)?;
            let order = raised(desk.order, &members);
            let moved = order != desk.order;
            plan.raise = moved;
            plan.changing = told_all(&order, &members, target, SHOW, STILL);
            let others_seen = seen_others(desk, &members, target);
            if active && moved {
                return Err(Unmeasured::GroupBehindWindow);
            }
            if shown {
                if moved {
                    if others_seen.saturating_add(1) != members.len() {
                        return Err(Unmeasured::GroupBehindWindow);
                    }
                    plan.paint.clone_from(&members);
                    plan.changed = told_all(&order, &members, target, STILL | NO_CLIENT, STILL | NO_CLIENT);
                }
            } else {
                plan.paint.push(target);
                if moved {
                    if others_seen != 0 {
                        return Err(Unmeasured::GroupBehindWindow);
                    }
                    plan.changed = told_all(&order, &members, target, SHOW | NO_CLIENT | STATE_CHANGED, STILL | NO_CLIENT | NO_REDRAW);
                } else {
                    plan.changed.push(told(&order, target, SHOW | NO_CLIENT | STATE_CHANGED | NO_ORDER));
                }
            }
        }
    }
    Ok(plan)
}
