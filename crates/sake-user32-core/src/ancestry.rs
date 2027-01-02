//! ウィンドウの木を辿る問い合わせ (`GetAncestor`・`IsChild`・`GetTopWindow`)。
//!
//! Windows 実機 (guest/wintree.golden、親子と持ち主のある隠れたウィンドウの木) で測った規則:
//! - GetAncestor の GA_PARENT は子なら親、親の無いウィンドウはデスクトップ (持ち主では無い)。GA_ROOT は親を辿った一番上。
//!   GA_ROOTOWNER は GetParent の答え (子の親か、WS_POPUP の持ち主) を辿った一番上で、重なるウィンドウの持ち主へは進まない。他の番号は
//!   ERROR_INVALID_PARAMETER で 0。デスクトップの測った番号の答えは 0 で、最後のエラーは変えない。
//! - IsChild は WS_CHILD の親だけを辿る (持ち主とデスクトップは親と見ない)。どちらかが無いウィンドウなら
//!   ERROR_INVALID_WINDOW_HANDLE で FALSE。
//! - GetTopWindow は NULL とデスクトップならこのプログラムの最上位のウィンドウの重なりの順の先頭 (guest/zorder.golden)。他は最初の子、
//!   無ければ最後のエラーを変えずに 0。
//! - 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::restyle::{WS_CHILD, WS_POPUP};
use crate::stray::{Strays, missing};
use crate::window::{DESKTOP, Family};
use crate::windows::Windows;

/// 重なりの順の先頭を知る状態。
pub trait TopWindows {
    /// このプログラムの最上位のウィンドウのうち、列挙が最初に渡すもの。無ければ `None`。
    fn front(&self) -> Option<Hwnd>;
}

/// 木を辿る関数の見る状態。
pub struct Tree<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドルの種類。
    pub strays: Strays<'a>,
    /// 重なりの順。
    pub top: &'a dyn TopWindows,
}

/// 親の語 (GetWindowLongA の GWL_HWNDPARENT の答え)。
///
/// # 契約
/// - 後: 子は親の番号、持ち主のあるウィンドウは持ち主の番号 (guest/ownedpop.golden の long_parent、guest/dlgowner.golden の parent・hwndparent)、どちらも無ければ 0 (Windows 実機 guest/dialog.golden の dlg.parent) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgowner::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_family_long_words)
#[must_use]
pub const fn parent_word(family: Family) -> u32 {
    match family {
        Family::Child { parent, .. } => parent.0,
        Family::Owned { owner } => owner.0,
        Family::Top => 0,
    }
}

/// 番号の語 (GetWindowLongA の `GWL_ID` と `GetDlgCtrlID` の答え)。
///
/// # 契約
/// - 後: 子はその番号、親の無いウィンドウは 0 (Windows 実機 guest/dialog.golden の ctrlid.dlg) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_family_long_words)
#[must_use]
pub const fn id_word(family: Family) -> u32 {
    match family {
        Family::Child { id, .. } => id,
        Family::Top | Family::Owned { .. } => 0,
    }
}

/// `EnumWindows` と `FindWindowA` が見るウィンドウか (親の無いウィンドウだけ。子は親の下に隠れる)。
///
/// # 契約
/// - 後: 親の無いウィンドウ (持ち主があってもよい) なら真 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_family_long_words)
#[must_use]
pub const fn listed(family: Family) -> bool {
    matches!(family, Family::Top | Family::Owned { .. })
}

/// GetParent の答え: 様式 `style` のウィンドウの親か持ち主。
///
/// # 契約
/// - 後: 子は親の番号。持ち主のあるウィンドウは、SetWindowLong で WS_CHILD にしたものはデスクトップ (guest/restylechild.golden の restyled)、他の WS_POPUP なら持ち主の番号 (Windows 実機 guest/ownedpop.golden の parent)、重なるウィンドウなら 0。どちらも無ければ 0 @test(sake::guests ownedpop::the_default_host_matches_windows) @test(sake::guests restylechild::the_default_host_matches_windows) @kani(user_family_get_parent)
#[must_use]
pub const fn parent_answer(family: Family, style: u32) -> u32 {
    match family {
        Family::Owned { owner } => {
            if style & WS_CHILD != 0 {
                DESKTOP
            } else if style & WS_POPUP == 0 {
                0
            } else {
                owner.0
            }
        }
        Family::Child { .. } | Family::Top => parent_word(family),
    }
}

/// GetAncestor の番号の指す先祖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ancestor {
    /// GA_PARENT。
    Parent,
    /// GA_ROOT。
    Root,
    /// GA_ROOTOWNER。
    RootOwner,
}

/// GetAncestor の番号 `flags` の指す先祖。
///
/// # 契約
/// - 拒む: 1 から 3 の他の番号は `None`
/// - 後: 1 は GA_PARENT、2 は GA_ROOT、3 は GA_ROOTOWNER @kani(user_ancestor_step)
const fn ancestor(flags: u32) -> Option<Ancestor> {
    match flags {
        1 => Some(Ancestor::Parent),
        2 => Some(Ancestor::Root),
        3 => Some(Ancestor::RootOwner),
        _ => None,
    }
}

/// 先祖 `wanted` へ、様式 `style` で家族の位置が `family` のウィンドウから一つ上がった先。
///
/// # 契約
/// - 拒む: 上がらない (そのウィンドウが答え) なら `None`
/// - 後: 子は親。GA_ROOTOWNER なら [`parent_answer`] の持ち主かデスクトップへも上がる @kani(user_ancestor_step) @test(sake::guests restylechild::the_default_host_matches_windows)
const fn above(wanted: Ancestor, family: Family, style: u32) -> Option<Hwnd> {
    match family {
        Family::Child { parent, .. } => Some(parent),
        Family::Owned { .. } | Family::Top => match (wanted, parent_answer(family, style)) {
            (Ancestor::RootOwner, owner) if owner != 0 => Some(Hwnd(owner)),
            _ => None,
        },
    }
}

/// `hwnd` の親を辿った一番上の、子でないウィンドウ (GA_ROOT)。子を持ち主にして作るウィンドウは、これを持ち主にする (guest/childowner.golden)。
///
/// # 契約
/// - 後: 子でないウィンドウと無いウィンドウは `hwnd` @test(ancestors_stop_where_the_chain_of_parents_ends)
#[must_use]
pub fn root(windows: &Windows, hwnd: Hwnd) -> Hwnd {
    climbed(windows, hwnd, Ancestor::Root)
}

/// `hwnd` から [`above`] を辿った一番上 (GA_ROOT か GA_ROOTOWNER の答え)。
fn climbed(windows: &Windows, hwnd: Hwnd, wanted: Ancestor) -> Hwnd {
    let mut at = hwnd;
    while let Some(up) = windows.get(&at).and_then(|window| above(wanted, window.family, window.style)) {
        at = up;
    }
    at
}

/// `GetAncestor`。
///
/// # Errors
///
/// 開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: 番号の指す先祖。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、範囲の外の番号は ERROR_INVALID_PARAMETER で 0。デスクトップは 0 @test(ancestors_stop_where_the_chain_of_parents_ends) @test(sake::guests wintree::the_default_host_matches_windows)
pub fn get_ancestor(tree: Tree<'_>, (hwnd, flags): (Hwnd, Flags)) -> Result<Answer, Halt> {
    let family = if hwnd.0 == DESKTOP {
        None
    } else {
        match tree.windows.get(&hwnd) {
            Some(window) => Some(window.family),
            None => return missing(&tree.strays, hwnd, 0),
        }
    };
    let Some(wanted) = ancestor(flags.0) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    };
    Ok(Answer::new(match (family, wanted) {
        (None, _) => 0,
        (Some(Family::Child { parent, .. }), Ancestor::Parent) => parent.0,
        (Some(Family::Owned { .. } | Family::Top), Ancestor::Parent) => DESKTOP,
        (Some(_), Ancestor::Root | Ancestor::RootOwner) => climbed(tree.windows, hwnd, wanted).0,
    }))
}

/// IsChild で、家族の位置が `family` のウィンドウから親へ一つ上がった先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Climb {
    /// 探す親に着いた。
    Arrived,
    /// 着いていない親。
    Up(Hwnd),
    /// 子でないので、もう上がらない (持ち主へは上がらない)。
    Ended,
}

/// 親 `parent` を探して、家族の位置が `family` のウィンドウから一つ上がる。
///
/// # 契約
/// - 後: 子なら、その親が `parent` かどうか。子でなければ [`Climb::Ended`] @kani(user_child_climb)
const fn climb(family: Family, parent: u32) -> Climb {
    match family {
        Family::Child { parent: up, .. } => {
            if up.0 == parent {
                Climb::Arrived
            } else {
                Climb::Up(up)
            }
        }
        Family::Owned { .. } | Family::Top => Climb::Ended,
    }
}

/// 子孫と先祖の組。
#[derive(Clone, Copy, Debug)]
pub struct Lineage {
    /// 子孫かを問うウィンドウ。
    pub child: Hwnd,
    /// 先祖かを問うウィンドウ。
    pub ancestor: Hwnd,
}

/// `child` の WS_CHILD の親を辿って `ancestor` に着くか。
///
/// # 契約
/// - 後: 上の通り。自身は先祖でない @test(a_window_is_a_child_of_exactly_its_ancestors)
#[must_use]
pub fn descends(windows: &Windows, Lineage { child, ancestor }: Lineage) -> bool {
    let mut at = child;
    while let Some(window) = windows.get(&at) {
        match climb(window.family, ancestor.0) {
            Climb::Arrived => return true,
            Climb::Up(up) => at = up,
            Climb::Ended => break,
        }
    }
    false
}

/// `IsChild`。
///
/// # Errors
///
/// 開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: `hwnd` の WS_CHILD の親を辿って `parent` に着けば TRUE、着かなければ FALSE。どちらかが無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_window_is_a_child_of_exactly_its_ancestors) @test(sake::guests wintree::the_default_host_matches_windows)
pub fn is_child(tree: Tree<'_>, (parent, hwnd): (Hwnd, Hwnd)) -> Result<Answer, Halt> {
    for asked in [parent, hwnd] {
        if asked.0 != DESKTOP && tree.windows.get(&asked).is_none() {
            return missing(&tree.strays, asked, FALSE);
        }
    }
    let found = descends(tree.windows, Lineage { child: hwnd, ancestor: parent });
    Ok(Answer::new(if found { TRUE } else { FALSE }))
}

/// Z 順の上からの子の並び `children` の最初のハンドル。
///
/// # 契約
/// - 後: 一番上の子、無ければ 0 @kani(user_top_child)
fn top_child(children: &[Hwnd]) -> u32 {
    children.first().map(|child| child.0).absent(Absent::Empty, 0)
}

/// `GetTopWindow`。
///
/// # Errors
///
/// 開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: NULL とデスクトップは重なりの順の先頭、他は最初の子 (無ければ 0)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(the_top_window_is_the_front_or_the_first_child) @test(sake::guests wintree::the_default_host_matches_windows)
pub fn get_top_window(tree: Tree<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if hwnd.0 == 0 || hwnd.0 == DESKTOP {
        return Ok(Answer::new(tree.top.front().map(|front| front.0).absent(Absent::Empty, 0)));
    }
    match tree.windows.get(&hwnd) {
        Some(window) => Ok(Answer::new(top_child(&window.children))),
        None => missing(&tree.strays, hwnd, 0),
    }
}
