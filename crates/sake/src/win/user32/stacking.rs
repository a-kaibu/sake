//! 最上位のウィンドウの重なりの先頭と、一緒に動くウィンドウの組。
//!
//! Windows 実機 (guest/reframeshown.golden の order、guest/ownedpop.golden) の決まり:
//! - 既定の IME のウィンドウ ([`super::imewnd`]) は、スレッドで最初の最上位のウィンドウを持ち主にし、いつも持ち主のすぐ上にある。
//!   他の最上位のウィンドウは、自分が持ち主になるまで何とも組にならない。
//! - HWND_TOP の SetWindowPos は、もう先頭にあるウィンドウには SWP_NOZORDER を足す。SWP_NOOWNERZORDER を付ければウィンドウだけが先頭へ
//!   行き、付けなければ組ごと動くので、組のあるウィンドウは持ち主のものの下になり、もう一度呼んでも SWP_NOZORDER は付かない。
//! - 作る・見せる・活性にするときも組ごと先頭へ行く。

#[cfg(kani)]
mod proofs;

use super::{Family, Hwnd, User, Window};
use crate::win::companions::Deed;
use crate::win::ctx::Ctx;

/// ウィンドウの重なりの立場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Standing {
    /// 一緒に動くウィンドウ (既定の IME のウィンドウか、持ち主が自分のウィンドウ) がある。
    pub grouped: bool,
    /// 重なりの先頭にいる。
    pub front: bool,
}

/// 立場 `standing` のウィンドウを先頭へ動かした後、ウィンドウそのものが先頭にいるか (`alone` は SWP_NOOWNERZORDER)。
///
/// # 契約
/// - 後: 組が無いか、組を残して動かしたなら真 @kani(user_raised_front) @test(sake::guests reframeshown::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Standing, bool) -> bool)]
pub(in crate::win::user32) const fn raised_front(standing: Standing, alone: bool) -> bool {
    alone || !standing.grouped
}

/// ウィンドウ `window` が最上位 (子でない) か。
///
/// # 契約
/// - 後: 子でなければ真 @test(sake::guests reframeshown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Window) -> bool)]
const fn top_level(window: &Window) -> bool {
    !matches!(window.family, Family::Child { .. })
}

impl User {
    /// ウィンドウ `hwnd` の重なりの立場。
    ///
    /// # 契約
    /// - 後: スレッドの最上位のウィンドウで最初に作られた (番号の最も小さい) ものか、持ち主が `hwnd` のウィンドウがあれば組があり、覚えた先頭が `hwnd` なら先頭 @test(sake::guests reframeshown::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&User, Hwnd) -> Standing)]
    pub(in crate::win::user32) fn standing(&self, hwnd: Hwnd) -> Standing {
        let thread = self.windows.get(&hwnd).map(|window| window.thread);
        let eldest = self.windows.iter().find(|(_, window)| Some(window.thread) == thread && top_level(window)).map(|(first, _)| *first);
        Standing { grouped: eldest == Some(hwnd) || super::family::owned(self, hwnd).is_some(), front: self.desktop.front == Some(hwnd) }
    }

    /// ウィンドウ `hwnd` を重なりの先頭へ動かしたことを覚える (`alone` は SWP_NOOWNERZORDER)。見えるウィンドウの並び
    /// ([`super::input::Desktop::zorder`]) は変えない。
    ///
    /// # 契約
    /// - 後: [`raised_front`] なら先頭は `hwnd`、他は先頭を持たない (先頭は組の他のウィンドウ)。最前面の様式のウィンドウは別の組の並びなので、何も変えない @test(sake::guests reframeshown::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd, bool))]
    pub(in crate::win::user32) fn fronted(&mut self, hwnd: Hwnd, alone: bool) {
        if self.windows.get(&hwnd).is_some_and(|window| !top_level(window) || window.ex_style & super::frame::WS_EX_TOPMOST != 0) {
            return;
        }
        self.desktop.front = raised_front(self.standing(hwnd), alone).then_some(hwnd);
    }

    /// 隠れたウィンドウ `hwnd` を、前面にしないで活性にする。見えるウィンドウの並びには入らないが、重なりの先頭へは組ごと行く。
    ///
    /// # 契約
    /// - 後: `hwnd` は前面でない活性のウィンドウ、重なりの先頭は [`User::fronted`] の通り @test(sake::guests widewin::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd))]
    pub(in crate::win::user32) fn activate_hidden(&mut self, hwnd: Hwnd) {
        self.desktop.activation.activate_behind(hwnd);
        self.fronted(hwnd, false);
    }
}

/// 作ったウィンドウ `window` を表の `hwnd` に入れ、重なりの先頭へ動かす。
///
/// # 契約
/// - 後: 表に入り、[`Deed::Window`] をしたことになり、重なりの先頭は [`User::fronted`] の通り @test(sake::guests reframeshown::the_default_host_matches_windows) @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ハンドルはどの値でも (表に入れるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Window))]
pub(in crate::win::user32) fn enter(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, window: Window) {
    ctx.dll_mut().windows.insert(hwnd, window);
    ctx.parts().1.deeds.mark(Deed::Window);
    ctx.dll_mut().fronted(hwnd, false);
}
