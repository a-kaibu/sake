//! 最上位のウィンドウの重なりの順 (隠れたものも含む) と、一緒に動くウィンドウの組。
//!
//! Windows 実機 (guest/reframeshown.golden の order、guest/ownedpop.golden) の決まり:
//! - 既定の IME のウィンドウ ([`super::imewnd`]) は、スレッドで最初の最上位のウィンドウを持ち主にし、いつも持ち主のすぐ上にある。
//!   他の最上位のウィンドウは、自分が持ち主になるまで何とも組にならない。
//! - HWND_TOP の SetWindowPos は、もう先頭にあるウィンドウには SWP_NOZORDER を足す。SWP_NOOWNERZORDER を付ければウィンドウだけが先頭へ
//!   行き、付けなければ組ごと動くので、組のあるウィンドウは持ち主のものの下になり、もう一度呼んでも SWP_NOZORDER は付かない。
//! - 見せる・活性にするときも組ごと先頭へ行く。作ったウィンドウは、それだけが先頭に入り、持ち主は動かない。
//! - 組ごと先頭へ行くウィンドウは、自分を (直にでも間にはさんででも) 持ち主にするものをすぐ上に連れ、その下に、同じ持ち主を辿る他の
//!   ウィンドウと持ち主が今の順のまま続く (guest/enumthread.golden の hidden.*・shown.*)。隠しても順は変わらない。
//! - 前面にいないプロセスの SetWindowPos(HWND_TOP) と作成は、見えるウィンドウを越えない (guest/raiseback.golden。[`User::lifted`])。
//! - WS_EX_TOPMOST のウィンドウは、いつもそうでないウィンドウの前にある。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use super::{Family, Hwnd, User, Window};
use sake_user32_core::restack::{self, Desk, Place, Plan, Unmeasured};
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;

/// ウィンドウの重なりの立場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Standing {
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
pub(crate) const fn raised_front(standing: Standing, alone: bool) -> bool {
    alone || !standing.grouped
}

/// ウィンドウ `window` が最上位 (子でない) か。
///
/// # 契約
/// - 後: 子でなければ真 @test(sake::guests reframeshown::the_default_host_matches_windows)
const fn top_level(window: &Window) -> bool {
    !matches!(window.family, Family::Child { .. })
}

/// 重なりの先頭への動かし方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lift {
    /// 作ったウィンドウを入れる。
    Created,
    /// 組ごと動かす。
    Group,
    /// ウィンドウだけを動かす (SWP_NOOWNERZORDER)。
    Alone,
}

/// 先頭へ動かすウィンドウとの間柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kin {
    /// 動かすウィンドウ自身か、持ち主を辿るとそれに着くもの。
    Moved,
    /// 持ち主を辿った先が同じもの。
    Relative,
    /// 他のもの。
    Stranger,
}

/// 動かした後の重なりの順の段 (小さいものが前。同じ段の中は今の順のまま)。
///
/// # 契約
/// - 後: 最前面のものは 0 から 2、他は 3 から 5。その中では、動かしたもの・同じ組のもの・他の順 @kani(user_stack_layers) @test(topmost_windows_stay_in_front)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool, Kin) -> u8{v: v < 6})]
const fn layer(topmost: bool, kin: Kin) -> u8 {
    match (topmost, kin) {
        (true, Kin::Moved) => 0,
        (true, Kin::Relative) => 1,
        (true, Kin::Stranger) => 2,
        (false, Kin::Moved) => 3,
        (false, Kin::Relative) => 4,
        (false, Kin::Stranger) => 5,
    }
}

/// 最上位のウィンドウの全ての重なりの順 (前から。隠れたものも含む)。
///
/// 並べるのはこのモジュールだけで、他は [`Stack::front_first`] で読む (中身を外へ書かせないので、順を他の決まりで変えられない)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub(crate) struct Stack(Vec<Hwnd>);

impl Stack {
    /// 前から並んだウィンドウ。
    ///
    /// # 契約
    /// - 後: 重なりの順の全てのウィンドウ @test(topmost_windows_stay_in_front)
    #[must_use]
    pub(crate) fn front_first(&self) -> &[Hwnd] {
        &self.0
    }

    /// 壊したウィンドウ `hwnd` を外す。他の順は変えない。
    ///
    /// # 契約
    /// - 後: `hwnd` が無く、他は今の順のまま @test(sake::guests enumthread::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (無ければ何もしない)
    #[flux_rs::spec(fn(&mut Stack, Hwnd))]
    pub(crate) fn remove(&mut self, hwnd: Hwnd) {
        self.0.retain(|entry| *entry != hwnd);
    }
}

/// 前面にいないプロセスが動かした後の重なりの順の段 (`above` は最も前の見えるウィンドウより前にいたもの。小さいものが前)。
///
/// # 契約
/// - 後: 前にいたものは 0 で動かず、その下に動かしたもの・同じ組のもの・他の順 @kani(user_stack_held) @test(a_background_lift_stops_at_the_shown_window)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool, Kin) -> u8{v: v < 4})]
const fn held_layer(above: bool, kin: Kin) -> u8 {
    match (above, kin) {
        (true, Kin::Moved | Kin::Relative | Kin::Stranger) => 0,
        (false, Kin::Moved) => 1,
        (false, Kin::Relative) => 2,
        (false, Kin::Stranger) => 3,
    }
}

impl User {
    /// スレッド `thread` の既定の IME のウィンドウの持ち主 (そのスレッドで最初の最上位のウィンドウ)。
    ///
    /// # 契約
    /// - 拒む: 最上位のウィンドウが無ければ `None`
    /// - 後: 番号の最も小さい最上位のウィンドウ @test(sake::guests zorder::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(crate) fn ime_owner(&self, thread: kome::ThreadId) -> Option<Hwnd> {
        self.windows.iter().find(|(_, window)| window.thread == thread && top_level(window)).map(|(first, _)| *first)
    }

    /// 今の重なりの順で、`target` を `place` へ動かすことの全て。
    ///
    /// # Errors
    /// 測っていない組み合わせ。
    ///
    /// # 契約
    /// - 後: [`restack::plan`] の答え @test(sake::guests zorder::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub(crate) fn restack_plan(&self, target: Hwnd, place: Place<Hwnd>) -> Result<Plan<Hwnd>, Unmeasured> {
        let thread = self.windows.get(&target).map(|window| window.thread);
        let desk = Desk {
            order: self.desktop.stack.front_first(),
            sunk: &self.desktop.sunk,
            ime_host: self.desktop.ime_host,
            ime_owner: thread.and_then(|thread| self.ime_owner(thread)),
        };
        restack::plan(desk, target, place, |window| self.windows.get(&window).and_then(|window| super::family::owner(window.family)))
    }

    /// `target` を `place` へ動かした後の順にする。
    ///
    /// # 契約
    /// - 後: 重なりの順・沈んだもの・IME のウィンドウの下のウィンドウは [`User::restack_plan`] の通り。動かせなければ何も変えない @test(sake::guests zorder::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub(crate) fn restack(&mut self, target: Hwnd, place: Place<Hwnd>) -> Result<(), Unmeasured> {
        let plan = self.restack_plan(target, place)?;
        if self.desktop.front.is_some_and(|front| plan.order.first() != Some(&front)) {
            self.desktop.front = None;
        }
        self.desktop.stack = Stack(plan.order);
        self.desktop.sunk = plan.sunk;
        self.desktop.ime_host = plan.ime_host;
        Ok(())
    }

    /// ウィンドウ `hwnd` の持ち主を辿った先の、持ち主の無いウィンドウ。途中で `through` を通ったかも返す (`hwnd` 自身も数える)。
    ///
    /// # 契約
    /// - 後: 辿った先と、`through` が `hwnd` か途中か辿った先なら真 @test(a_lifted_window_brings_its_owner_and_siblings)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    fn eldest_owner(&self, hwnd: Hwnd, through: Hwnd) -> (Hwnd, bool) {
        let mut at = hwnd;
        let mut passed = at == through;
        while let Some(owner) = self.windows.get(&at).and_then(|window| super::family::owner(window.family)) {
            at = owner;
            passed |= at == through;
        }
        (at, passed)
    }

    /// ウィンドウ `other` の、先頭へ動かすウィンドウ `hwnd` との間柄。
    ///
    /// # 契約
    /// - 後: 組ごと動かすなら、持ち主を辿って `hwnd` に着けば [`Kin::Moved`]、辿った先が同じなら [`Kin::Relative`]。他の動かし方では `hwnd` だけが [`Kin::Moved`] @test(a_lifted_window_brings_its_owner_and_siblings)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    fn kin(&self, other: Hwnd, hwnd: Hwnd, lift: Lift) -> Kin {
        match lift {
            Lift::Created | Lift::Alone => if other == hwnd { Kin::Moved } else { Kin::Stranger },
            Lift::Group => match self.eldest_owner(other, hwnd) {
                (_, true) => Kin::Moved,
                (eldest, false) => if eldest == self.eldest_owner(hwnd, hwnd).0 { Kin::Relative } else { Kin::Stranger },
            },
        }
    }

    /// 列挙が渡す最上位のウィンドウの並び (前から)。
    ///
    /// # 契約
    /// - 後: 重なりの順。隠れた持ち主の下に置いたままのフォーム ([`super::input::Desktop::under_owner`]) だけは、その隠れた持ち主を辿ったもののすぐ後ろ @test(sake::guests enumthread::the_default_host_matches_windows) @test(sake::wizard wizlong_matches_japanese_windows)
    #[must_use]
    pub(crate) fn listing(&self) -> Vec<Hwnd> {
        let mut order = self.desktop.stack.front_first().to_vec();
        let Some(form) = self.desktop.under_owner else { return order };
        let mut above = Vec::new();
        let mut at = form;
        while let Some(owner) = self.windows.get(&at).and_then(|window| super::family::owner(window.family)).filter(|owner| self.windows.get(owner).is_some_and(|window| !window.visible())) {
            above.push(owner);
            at = owner;
        }
        order.retain(|hwnd| !above.contains(hwnd));
        let place = order.iter().position(|hwnd| *hwnd == form).absent(Absent::NotFound, order.len());
        order.splice(place..place, above);
        order
    }

    /// 最も前の見えるウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 見えるウィンドウが無ければ `None`
    /// - 後: 重なりの順で最初の見えるウィンドウ @test(sake::guests otherwin::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn frontmost(&self) -> Option<Hwnd> {
        self.desktop.stack.front_first().iter().copied().find(|hwnd| self.windows.get(hwnd).is_some_and(super::Window::visible))
    }

    /// ウィンドウ `hwnd` を組ごと重なりの先頭へ動かす。
    ///
    /// # 契約
    /// - 後: [`User::fronted`] の [`Lift::Group`] で、隠れた持ち主の下に置いた印は消える @test(sake::guests enumthread::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd))]
    pub(crate) fn raise(&mut self, hwnd: Hwnd) {
        if self.desktop.under_owner == Some(hwnd) {
            self.desktop.under_owner = None;
        }
        self.fronted(hwnd, Lift::Group);
    }

    /// 見せたばかりのウィンドウ `hwnd` を組ごと前へ動かし、隠れた持ち主の下に置いた印を付ける。
    ///
    /// # 契約
    /// - 後: [`User::raise`] の後、次に前へ出すまで [`User::listing`] は隠れた持ち主の下に置く @test(sake::wizard wizlong_matches_japanese_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd))]
    pub(crate) fn raise_shown(&mut self, hwnd: Hwnd) {
        self.raise(hwnd);
        self.desktop.under_owner = Some(hwnd);
    }

    /// ウィンドウ `hwnd` の重なりの立場。
    ///
    /// # 契約
    /// - 後: スレッドの最上位のウィンドウで最初に作られた (番号の最も小さい) ものか、持ち主が `hwnd` のウィンドウがあれば組があり、覚えた先頭が `hwnd` なら先頭 @test(sake::guests reframeshown::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub(crate) fn standing(&self, hwnd: Hwnd) -> Standing {
        let thread = self.windows.get(&hwnd).map(|window| window.thread);
        let eldest = self.windows.iter().find(|(_, window)| Some(window.thread) == thread && top_level(window)).map(|(first, _)| *first);
        Standing { grouped: eldest == Some(hwnd) || super::family::owned(self, hwnd).is_some(), front: self.desktop.front == Some(hwnd) }
    }

    /// ウィンドウ `hwnd` を重なりの先頭へ `lift` の動かし方で動かす (まだ順に無ければ入れる)。
    ///
    /// # 契約
    /// - 後: 重なりの順は [`layer`] の段の順で、同じ段の中は今の順のまま。最前面の様式でなければ、[`raised_front`] なら先頭は `hwnd`、他は先頭を持たない (先頭は組の他のウィンドウ)。子なら何も変えない @test(sake::guests enumthread::the_default_host_matches_windows) @test(sake::guests reframeshown::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd, Lift))]
    pub(crate) fn fronted(&mut self, hwnd: Hwnd, lift: Lift) {
        if self.windows.get(&hwnd).is_some_and(|window| !top_level(window)) {
            return;
        }
        let topmost = |target: Hwnd| self.windows.get(&target).is_some_and(|window| window.ex_style & super::frame::WS_EX_TOPMOST != 0);
        let Stack(mut stack) = core::mem::take(&mut self.desktop.stack);
        if !stack.contains(&hwnd) {
            stack.insert(0, hwnd);
        }
        stack.sort_by_key(|other| layer(topmost(*other), self.kin(*other, hwnd, lift)));
        let ordinary = !topmost(hwnd);
        self.desktop.stack = Stack(stack);
        // 前へ出たウィンドウは他のアプリより下ではない。
        self.desktop.sunk.retain(|sunk| *sunk != hwnd);
        if ordinary {
            self.desktop.front = raised_front(self.standing(hwnd), lift == Lift::Alone).then_some(hwnd);
        }
    }

    /// SetWindowPos の HWND_TOP か作成 (`lift`) で、ウィンドウ `hwnd` を重なりの前へ動かす (まだ順に無ければ入れる)。
    ///
    /// 前面にいるプロセスなら先頭へ行く ([`User::fronted`])。前面にいなければ、見えるウィンドウを越えない:
    /// - 作ったウィンドウは、最も前の見えるウィンドウのすぐ上に入る。見えるものが無ければ先頭。
    /// - 最も前の見えるウィンドウより後ろにいるウィンドウは、組ごと (`lift` が [`Lift::Alone`] ならそれだけ) そのすぐ上へ行く。
    ///   もう上にいるか、見えるものが無ければ動かない。
    /// - 動かないときも、組ごとなら、持ち主を自分のウィンドウの並びの終わりのすぐ下へ寄せる。
    ///
    /// # 契約
    /// - 後: 上の規則。最前面の様式なら前面にいるときと同じ。子なら何も変えない @test(sake::guests raiseback::the_default_host_matches_windows) @test(sake::guests enumthread::the_default_host_matches_windows) @test(a_background_lift_stops_at_the_shown_window)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd, Lift))]
    pub(crate) fn lifted(&mut self, hwnd: Hwnd, lift: Lift) {
        let Some(window) = self.windows.get(&hwnd).filter(|window| top_level(window)) else { return };
        if window.ex_style & super::frame::WS_EX_TOPMOST != 0 || self.desktop.activation.foreground().is_some() {
            return self.fronted(hwnd, lift);
        }
        let owner = super::family::owner(window.family);
        let Stack(mut stack) = core::mem::take(&mut self.desktop.stack);
        let place = stack.iter().position(|other| *other == hwnd);
        let shown = stack.iter().position(|other| self.windows.get(other).is_some_and(|window| window.visible() && window.ex_style & super::frame::WS_EX_TOPMOST == 0));
        if place.is_none() || place.zip(shown).is_some_and(|(place, shown)| place > shown) {
            if place.is_none() {
                stack.push(hwnd);
            }
            let ahead = |other: Hwnd| self.windows.get(&other).is_some_and(|window| window.ex_style & super::frame::WS_EX_TOPMOST != 0);
            let above: Vec<Hwnd> = stack.iter().copied().take(shown.absent_with(Absent::NotFound, || stack.iter().take_while(|other| ahead(**other)).count())).collect();
            stack.sort_by_key(|other| held_layer(above.contains(other), self.kin(*other, hwnd, lift)));
        } else if let (Lift::Group, Some(owner)) = (lift, owner) {
            let last = stack.iter().rposition(|other| self.windows.get(other).is_some_and(|window| super::family::owner(window.family) == Some(owner)));
            let at = stack.iter().position(|other| *other == owner);
            if let (Some(last), Some(at)) = (last, at) && at > last.saturating_add(1) {
                stack.remove(at);
                stack.insert(last.saturating_add(1), owner);
            }
        }
        self.desktop.stack = Stack(stack);
        self.desktop.front = raised_front(self.standing(hwnd), lift == Lift::Alone).then_some(hwnd);
    }

    /// 隠れたウィンドウ `hwnd` を、前面にしないで活性にする。見えないままだが、重なりの先頭へは組ごと行く。
    ///
    /// # 契約
    /// - 後: `hwnd` は前面でない活性のウィンドウ、重なりの先頭は [`User::fronted`] の通り @test(sake::guests widewin::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd))]
    pub(crate) fn activate_hidden(&mut self, hwnd: Hwnd) {
        self.activate(hwnd, true);
        self.fronted(hwnd, Lift::Group);
    }
}

/// 作ったウィンドウ `window` を表の `hwnd` に入れ、重なりの先頭へ動かす。
///
/// # 契約
/// - 後: 表に入り、[`Deed::Window`] をしたことになり、重なりの順は [`User::lifted`] の通り @test(sake::guests reframeshown::the_default_host_matches_windows) @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ハンドルはどの値でも (表に入れるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Window))]
pub(crate) fn enter(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, window: Window) {
    let (user, surfaces, _) = super::needs::surfaces(ctx);
    user.open(surfaces, hwnd, window);
    ctx.parts().1.deeds.mark(Deed::Window);
    ctx.dll_mut().lifted(hwnd, Lift::Created);
}
