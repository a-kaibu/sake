//! 前面にいるアプリの、活性でない最上位のウィンドウを ShowWindow の SW_HIDE・SW_SHOWNOACTIVATE・SW_SHOWNA で見せるか隠すときの決まり。
//!
//! 全て Windows 実機 (guest/showhide.golden) で測った。
//! - SW_SHOWNOACTIVATE と SW_HIDE は重なりの順を変えず、そのウィンドウだけへ知らせる。
//! - SW_SHOWNA は持ち主の組ごと先頭へ動かす (HWND_TOP と違い、活性のウィンドウも越える)。順が変われば組の全てへ
//!   WM_WINDOWPOSCHANGED を送り、変わらなければ隠れていたウィンドウだけへ SWP_NOZORDER を付けて送る。
//! - 見えるウィンドウへの SW_SHOWNA は、順が変わらなければ WM_WINDOWPOSCHANGING だけを送る。

#[cfg(test)]
mod tests;

use crate::restack::{self, Unmeasured};

/// ShowWindow の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// SW_HIDE。
    Hide,
    /// SW_SHOWNOACTIVATE。
    NoActivate,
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
    /// 自分のウィンドウ。
    Window(W),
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
}

/// 呼び出しの前の様子。
#[derive(Clone, Copy, Debug)]
pub struct Desk<'a, W> {
    /// 最上位のウィンドウの順 (前から)。
    pub order: &'a [W],
    /// 見えるウィンドウ。
    pub visible: &'a [W],
}

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const STILL: u32 = 0x0013;
/// [`STILL`] | SWP_SHOWWINDOW。
const SHOW: u32 = 0x0053;
/// [`SHOW`] | SWP_NOZORDER。
const SHOW_IN_PLACE: u32 = 0x0057;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW。
const HIDE: u32 = 0x0097;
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

/// `target` を `command` で見せるか隠すことの全て。`owner` は持ち主を返す。隠れたウィンドウを隠すことと、見えるウィンドウへの
/// SW_SHOWNOACTIVATE は何も知らせない。
///
/// # Errors
/// 測っていない組み合わせ (持ち主の組に見えるものがあるまま順の変わる隠れたウィンドウを見せる、見える組の一部だけが見える) なら
/// [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
#[flux_rs::trusted]
pub fn plan<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, command: Command, owner: impl Fn(W) -> Option<W>) -> Result<Plan<W>, Unmeasured> {
    if !desk.order.contains(&target) {
        return Err(Unmeasured::Unlisted);
    }
    let shown = desk.visible.contains(&target);
    let mut plan = Plan { changing: Vec::new(), raise: false, paint: Vec::new(), changed: Vec::new() };
    let one = |behind, flags| Told { window: target, behind, flags };
    match command {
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
        Command::Hide | Command::NoActivate => {}
        Command::Raise => {
            let members = restack::group(desk.order, target, &owner)?;
            let mut order = members.clone();
            order.extend(desk.order.iter().copied().filter(|window| !members.contains(window)));
            let moved = order != desk.order;
            let told = |window: W, flags| {
                let behind = order.iter().take_while(|other| **other != window).last().map_or(Behind::Foreign, |previous| Behind::Window(*previous));
                Told { window, behind, flags }
            };
            plan.raise = moved;
            plan.changing = members.iter().map(|window| told(*window, if *window == target { SHOW } else { STILL })).collect();
            let others_seen = members.iter().filter(|window| **window != target && desk.visible.contains(window)).count();
            if shown {
                if moved {
                    if others_seen.saturating_add(1) != members.len() {
                        return Err(Unmeasured::GroupBehindWindow);
                    }
                    plan.paint.clone_from(&members);
                    plan.changed = members.iter().map(|window| told(*window, STILL | NO_CLIENT)).collect();
                }
            } else {
                plan.paint.push(target);
                if moved {
                    if others_seen != 0 {
                        return Err(Unmeasured::GroupBehindWindow);
                    }
                    plan.changed = members
                        .iter()
                        .map(|window| told(*window, if *window == target { SHOW | NO_CLIENT | STATE_CHANGED } else { STILL | NO_CLIENT | NO_REDRAW }))
                        .collect();
                } else {
                    plan.changed.push(told(target, SHOW | NO_CLIENT | STATE_CHANGED | NO_ORDER));
                }
            }
        }
    }
    Ok(plan)
}
