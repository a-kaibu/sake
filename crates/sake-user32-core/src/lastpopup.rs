//! 最後に活性だった持たれるウィンドウ (user32 の `GetLastActivePopup`)。
//!
//! Windows 実機 (guest/lastpopup.golden・guest/guiinfo.golden) で測った規則: 最後に活性だったウィンドウは、持ち主を辿った一番上の
//! ウィンドウだけが覚える。持たれるウィンドウは、さらに持つウィンドウが活性でも自分を返す。覚えたウィンドウが壊れればその持ち主に
//! 替わり、隠れただけでは変わらない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Halt};

use crate::stray::{Strays, missing};
use crate::window::DESKTOP;
use crate::windows::Windows;

/// 処理の関数の見る状態。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドルの種類。
    pub strays: Strays<'a>,
    /// 最後に活性だったウィンドウ。
    pub popups: &'a Popups,
}

/// 持ち主を辿った一番上のウィンドウごとの、最後に活性だった持たれるウィンドウ (一番上のウィンドウ自身なら入れない)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Popups(BTreeMap<Hwnd, Hwnd>);

/// 最後に活性だったウィンドウとして覚え終わったウィンドウ。[`Popups::activated`] だけが作り、ウィンドウを活性にする
/// `Activation::activate` と `Activation::activate_behind` はこれしか受けないので、覚えずに活性にする所は書けない。
///
/// ```compile_fail,E0423
/// let _ = sake_user32_core::lastpopup::Noted(sake_winapi::args::Hwnd(1));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noted(Hwnd);

impl Noted {
    /// 覚えたウィンドウ。
    ///
    /// # 契約
    /// - 後: 活性になるウィンドウ @test(sake::guests guiinfo::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

impl Popups {
    /// 一番上の持ち主が `root` のウィンドウ `hwnd` が活性になった。
    ///
    /// # 契約
    /// - 後: `root` の答えは `hwnd`。覚えた印を返す @test(sake::guests guiinfo::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Popups, Hwnd, Hwnd) -> Noted)]
    pub fn activated(&mut self, root: Hwnd, hwnd: Hwnd) -> Noted {
        if root == hwnd {
            self.0.remove(&root);
        } else {
            self.0.insert(root, hwnd);
        }
        Noted(hwnd)
    }

    /// 持ち主 `root` の、最後に活性だったウィンドウ。
    ///
    /// # 契約
    /// - 後: 覚えたウィンドウ、無ければ `root` @test(sake::guests guiinfo::the_default_host_matches_windows)
    #[must_use]
    pub fn last(&self, root: Hwnd) -> Hwnd {
        self.0.get(&root).copied().absent(Absent::Unset, root)
    }

    /// 持ち主 `owner` に持たれる (持ち主が無ければ `None`) ウィンドウ `hwnd` が無くなった。
    ///
    /// # 契約
    /// - 後: 一番上の持ち主としての `hwnd` を忘れ、最後に活性だったのが `hwnd` なら `owner` とする (隠れただけでは変わらない) @test(sake::guests lastpopup::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Popups, Hwnd, Option<Hwnd>))]
    pub fn forget(&mut self, hwnd: Hwnd, owner: Option<Hwnd>) {
        self.0.retain(|root, last| {
            let left = left(*root, *last, (hwnd, owner));
            *last = left.absent(Absent::NotFound, *last);
            left.is_some()
        });
    }
}

/// 一番上のウィンドウ `root` の最後に活性だったウィンドウ `last` が、`owner` に持たれるウィンドウ `gone` の無くなった後に替わるもの。
///
/// # 契約
/// - 拒む: 答えが `root` 自身になるか、`root` が無くなれば `None`
/// - 後: `last` が `gone` ならその持ち主、他は `last` @kani(user_popup_after_loss)
fn left(root: Hwnd, last: Hwnd, (gone, owner): (Hwnd, Option<Hwnd>)) -> Option<Hwnd> {
    let next = if last == gone { owner? } else { last };
    (root != gone && next != root).then_some(next)
}

/// `GetLastActivePopup`。
///
/// # Errors
///
/// 表に無くても Windows では本当のウィンドウである番号は扱わない。
///
/// # 契約
/// - 後: [`Popups::last`] (持ち主のあるウィンドウと子とデスクトップは自分)。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(a_window_answers_its_last_popup) @test(sake::guests lastpopup::the_default_host_matches_windows) @test(sake::guests guiinfo::the_default_host_matches_windows)
pub fn get_last_active_popup(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if hwnd.0 == DESKTOP {
        return Ok(Answer::new(hwnd.0));
    }
    if view.windows.get(&hwnd).is_none() {
        return missing(&view.strays, hwnd, 0);
    }
    Ok(Answer::new(view.popups.last(hwnd).0))
}
