//! 前面にいるアプリの見える最上位のウィンドウの、重なりの順と活性を替えるときの決まり (SetWindowPos の位置と大きさを替えない形・
//! BringWindowToTop・SetActiveWindow・SetFocus)。
//!
//! 全て Windows 実機 (guest/activate.golden) で測った。
//! - 持ち主の組ごと動き、順が変われば組の全てを描き直して WM_WINDOWPOSCHANGED を送る。
//! - 活性にする呼び出しは、後ろの窓の指定にかかわらず組を先頭へ動かす。順が変わらなくても、既定の IME のウィンドウが組の
//!   中 (先頭でないウィンドウのすぐ上) にいれば、活性にするウィンドウだけを描き直して知らせる。
//! - 既定の IME のウィンドウがすぐ上にいるウィンドウから見た後ろの窓は、ゲストの窓でない。

#[cfg(test)]
mod tests;

use crate::restack::{self, Unmeasured};
use crate::showing::{Behind, Told};

/// 行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To<W> {
    /// HWND_TOP。
    Top,
    /// HWND_BOTTOM (活性にしない)。
    Bottom,
    /// ウィンドウのすぐ下 (活性にしない)。
    Under(W),
    /// 先頭へ動かして活性にする。
    Active,
}

/// 呼び出しの前の様子。
#[derive(Clone, Copy, Debug)]
pub struct Desk<'a, W> {
    /// 最上位のウィンドウの順 (前から)。
    pub order: &'a [W],
    /// 既定の IME のウィンドウがすぐ上にいるウィンドウ。
    pub ime_host: Option<W>,
}

/// 呼び出しがすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan<W> {
    /// 動くウィンドウ (持ち主の組。前から)。
    pub group: Vec<W>,
    /// 順が変わる。
    pub moved: bool,
    /// WM_WINDOWPOSCHANGING を送るウィンドウ (送る順)。
    pub changing: Vec<Told<W>>,
    /// 描き直して WM_WINDOWPOSCHANGED を送るウィンドウ (送る順)。
    pub changed: Vec<Told<W>>,
}

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const STILL: u32 = 0x0013;
/// SWP_NOSIZE | SWP_NOMOVE。
const BRING: u32 = 0x0003;
/// WM_WINDOWPOSCHANGED の旗に足す SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE。
const NO_CLIENT: u32 = 0x1800;

/// `target` を `to` へ動かすことの全て。`owner` は持ち主を返す。
///
/// # Errors
/// 持ち主の組を持つウィンドウを他のウィンドウの後ろへ動かすなど、測っていない組み合わせなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
#[flux_rs::trusted]
pub fn plan<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, to: To<W>, owner: impl Fn(W) -> Option<W>) -> Result<Plan<W>, Unmeasured> {
    if !desk.order.contains(&target) {
        return Err(Unmeasured::Unlisted);
    }
    let group = restack::group(desk.order, target, &owner)?;
    let rest = desk.order.iter().copied().filter(|window| !group.contains(window));
    let order: Vec<W> = match to {
        To::Top | To::Active => group.iter().copied().chain(rest).collect(),
        To::Bottom => rest.chain(group.iter().copied()).collect(),
        To::Under(above) => {
            if group.len() != 1 || group.contains(&above) {
                return Err(Unmeasured::GroupBehindWindow);
            }
            let mut order: Vec<W> = rest.collect();
            let at = order.iter().position(|other| *other == above).ok_or(Unmeasured::Unlisted)?;
            order.insert(at.saturating_add(1), target);
            order
        }
    };
    let moved = order != desk.order;
    let active = to == To::Active;
    let front = group.first().copied();
    // 既定の IME のウィンドウが組の中 (組の先頭でないウィンドウのすぐ上) にいる。
    let hosted = desk.ime_host.is_some_and(|host| Some(host) != front && group.contains(&host));
    let told = |window: W, flags: u32| {
        let previous = order.iter().take_while(|other| **other != window).last().map_or(Behind::Foreign, |previous| Behind::Window(*previous));
        let behind = if to == To::Bottom && window == target && front == Some(target) {
            Behind::Bottom
        } else if desk.ime_host == Some(window) {
            Behind::Foreign
        } else {
            previous
        };
        Told { window, behind, flags }
    };
    let changing = group.iter().map(|window| told(*window, if active && *window == target { BRING } else { STILL })).collect();
    let notified: Vec<W> = if moved {
        group.clone()
    } else if active && hosted {
        vec![target]
    } else {
        Vec::new()
    };
    let changed = notified.iter().map(|window| told(*window, NO_CLIENT | if active && *window == target { BRING } else { STILL })).collect();
    Ok(Plan { group, moved, changing, changed })
}
