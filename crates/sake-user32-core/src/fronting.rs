//! 前面にいるアプリの見える最上位のウィンドウの、重なりの順と活性を替えるときの決まり (SetWindowPos の位置と大きさを替えない形・
//! BringWindowToTop・SetActiveWindow・SetFocus)。
//!
//! 全て Windows 実機 (guest/activate.golden) で測った。
//! - 持ち主の組ごと動き、順が変われば組の全てを描き直して WM_WINDOWPOSCHANGED を送る。
//! - 持ち主の持ち主がある組は、三つが一列に持つ一番下を活性にする形だけを測った (guest/dlgdeep.golden)。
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

/// 知らせる内容を決める、後の様子。
struct Scene<'a, W> {
    /// 後の順。
    order: &'a [W],
    /// 動く組の一番前。
    front: Option<W>,
    /// IME のウィンドウがすぐ上にいるウィンドウ。
    host: Option<W>,
    /// 行き先。
    to: To<W>,
    /// 呼び出しのウィンドウ。
    target: W,
}

impl<W: Copy + PartialEq> Scene<'_, W> {
    /// `window` について知らせること。
    fn told(&self, window: W, flags: u32) -> Told<W> {
        let mut behind = Behind::Foreign;
        for other in self.order {
            if *other == window {
                break;
            }
            behind = Behind::Window(*other);
        }
        if self.to == To::Bottom && window == self.target && self.front == Some(self.target) {
            behind = Behind::Bottom;
        } else if self.host == Some(window) {
            behind = Behind::Foreign;
        }
        Told { window, behind, flags }
    }
}

/// `target` を `to` へ動かすことの全て。`owner` は持ち主を返す。
///
/// # Errors
/// 持ち主の組を持つウィンドウを他のウィンドウの後ろへ動かすなど、測っていない組み合わせなら [`Unmeasured`]。
// Flux はウィンドウの名前の型引数の繰り返しで内部の誤りになるので、本体は信じる。順の性質は tests の試験で守る。
pub fn plan<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, to: To<W>, owner: impl Fn(W) -> Option<W>) -> Result<Plan<W>, Unmeasured> {
    planned(desk, target, to, owner, Notify::Moved)
}

/// 壊す持たれるウィンドウ (隠れて上にある) から持ち主 `target` へ活性を戻す [`plan`]。順が変わらなくても組の全てに WM_WINDOWPOSCHANGED を
/// 知らせる (Windows 実機 guest/childowner.golden の destroy)。
///
/// # Errors
/// [`plan`] と同じ。
pub fn handed_back<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, owner: impl Fn(W) -> Option<W>) -> Result<Plan<W>, Unmeasured> {
    planned(desk, target, To::Active, owner, Notify::Group)
}

/// WM_WINDOWPOSCHANGED を知らせる相手の決め方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Notify {
    /// 順が変わったときだけ組の全て。
    Moved,
    /// いつも組の全て。
    Group,
}

fn planned<W: Copy + PartialEq>(desk: Desk<'_, W>, target: W, to: To<W>, owner: impl Fn(W) -> Option<W>, notify: Notify) -> Result<Plan<W>, Unmeasured> {
    if !desk.order.contains(&target) {
        return Err(Unmeasured::Unlisted);
    }
    let group = if to == To::Active { restack::lineage(desk.order, target, &owner)? } else { restack::group(desk.order, target, &owner)? };
    let mut rest = restack::without(desk.order, &group);
    let order: Vec<W> = match to {
        To::Top | To::Active => {
            let mut order = group.clone();
            order.extend_from_slice(&rest);
            order
        }
        To::Bottom => {
            rest.extend_from_slice(&group);
            rest
        }
        To::Under(above) => {
            if group.len() != 1 || group.contains(&above) {
                return Err(Unmeasured::GroupBehindWindow);
            }
            restack::under(&rest, target, above)?
        }
    };
    let moved = order != desk.order;
    let active = to == To::Active;
    let front = group.first().copied();
    // 既定の IME のウィンドウが組の中 (組の先頭でないウィンドウのすぐ上) にいる。
    let hosted = match desk.ime_host {
        Some(host) => Some(host) != front && group.contains(&host),
        None => false,
    };
    let scene = Scene { order: &order, front, host: desk.ime_host, to, target };
    let mut changing = Vec::new();
    for window in &group {
        let flags = if active && *window == target { BRING } else { STILL };
        changing.push(scene.told(*window, flags));
    }
    let notified: Vec<W> = if moved || notify == Notify::Group {
        group.clone()
    } else if active && hosted {
        vec![target]
    } else {
        Vec::new()
    };
    let mut changed = Vec::new();
    for window in &notified {
        let flags = NO_CLIENT | if active && *window == target { BRING } else { STILL };
        changed.push(scene.told(*window, flags));
    }
    Ok(Plan { group, moved, changing, changed })
}

/// 活性のウィンドウ `gone` が壊れるときに活性を受け継ぐウィンドウ: 前から順 `order` で初めの、`gone` でなく、`shown` で、持ち主を辿って
/// `gone` に着かないもの。Windows 実機 (guest/twotop.golden の destroy.active と destroy.next)。
pub fn heir<W: Copy + PartialEq>(order: &[W], gone: W, shown: impl Fn(W) -> bool, owner: impl Fn(W) -> Option<W>) -> Option<W> {
    for window in order {
        let mut at = Some(*window);
        // 持ち主の鎖は並びより長くならない。
        for _ in order {
            at = match at {
                Some(at) if at != gone => owner(at),
                found => found,
            };
        }
        if at != Some(gone) && shown(*window) {
            return Some(*window);
        }
    }
    None
}

/// 並び `order` の前から順の、持ち主を辿って `root` に着くウィンドウ (`root` 自身は除く)。ShowOwnedPopups が知らせる順 (Windows 実機
/// guest/showowned.golden)。
pub fn owned_by<W: Copy + PartialEq>(order: &[W], root: W, owner: impl Fn(W) -> Option<W>) -> Vec<W> {
    let mut owned = Vec::new();
    for window in order {
        let mut at = owner(*window);
        // 持ち主の鎖は並びより長くならない。
        for _ in order {
            at = match at {
                Some(at) if at != root => owner(at),
                found => found,
            };
        }
        if at == Some(root) && *window != root {
            owned.push(*window);
        }
    }
    owned
}

/// ダイアログを終えて持ち主へ活性を返すときの、持ち主の持つ他のウィンドウ: 並び `order` の前から `member` のものを、
/// それぞれのすぐ上に来るもの (初めは終えるダイアログ `head`) と組にする (Windows 実機 guest/dlgsibling.golden)。
///
/// # 契約
/// - 後: `member` のものを `order` の順に、一つ前のもの (初めは `head`) と組にする @test(fronting::tests::the_trailing_windows_chain_from_the_head)
pub fn trailing<W: Copy + PartialEq>(order: &[W], head: W, member: impl Fn(W) -> bool) -> Vec<(W, W)> {
    let mut chain = Vec::new();
    let mut above = head;
    for window in order {
        if member(*window) {
            chain.push((*window, above));
            above = *window;
        }
    }
    chain
}
