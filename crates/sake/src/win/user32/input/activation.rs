//! 前面と活性のウィンドウ。
//!
//! 欄は隠し、変えるのはここの方法だけにする。どの変え方でも、活性のウィンドウが無いのに前面でない印だけが残ることも、
//! 活性のウィンドウがあるのに前面へ来る途中のウィンドウが残ることも無い。

use sake_save::Save;
use crate::win::args::Hwnd;
use crate::win::user32::threadinfo::Noted;

/// 前面と活性のウィンドウ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Activation {
    /// ホストのウィンドウがフォーカスを持つ (このアプリが前面になれる)。
    #[save(1)]
    focused: bool,
    /// 活性のウィンドウ (このプロセスの)。
    #[save(2)]
    active: Option<Hwnd>,
    /// 活性のウィンドウが前面でない (他のアプリが前面のまま。Windows 実機: SetWindowPos で見せた
    /// ウィンドウは、SetForegroundWindow まで前面にならない)。
    #[save(3)]
    behind: bool,
    /// 別のスレッドの SetForegroundWindow で前面になり、持ち主のスレッドがまだ活性にしていないウィンドウ。
    #[save(4)]
    coming: Option<Hwnd>,
}

impl Default for Activation {
    fn default() -> Activation {
        Activation { focused: true, active: None, behind: false, coming: None }
    }
}

impl Activation {
    /// ホストのウィンドウがフォーカスを持つか。
    ///
    /// # 契約
    /// - 後: ホストのウィンドウがフォーカスを持つか @kani(user_activation_changes)
    #[must_use]
    pub const fn focused(&self) -> bool {
        self.focused
    }

    /// 活性のウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 活性のウィンドウが無ければ `None`
    /// - 後: 活性のウィンドウ @kani(user_activation_changes)
    #[must_use]
    pub const fn active(&self) -> Option<Hwnd> {
        self.active
    }

    /// 活性のウィンドウが前面でないか。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウがあるのに他のアプリが前面のままか @kani(user_activation_changes)
    #[must_use]
    pub const fn behind(&self) -> bool {
        self.behind
    }

    /// 前面のウィンドウ (このプロセスの)。
    ///
    /// # 契約
    /// - 拒む: ホストのウィンドウがフォーカスを持たないか、活性のウィンドウが無いか前面でなければ `None`
    /// - 後: 活性のウィンドウ @kani(user_activation_changes)
    #[must_use]
    pub const fn foreground(&self) -> Option<Hwnd> {
        if self.focused && !self.behind { self.active } else { None }
    }

    /// 前面と活性を替える (全ての変え方がここを通る)。
    ///
    /// # 契約
    /// - 後: 欄は渡した値で、`behind` は活性のウィンドウがあるときだけ真に、`coming` は無いときだけ残りうる @kani(user_activation_changes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルと真偽はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, bool, Option<Hwnd>, bool, Option<Hwnd>))]
    const fn replace(&mut self, focused: bool, active: Option<Hwnd>, behind: bool, coming: Option<Hwnd>) {
        self.focused = focused;
        self.active = active;
        self.behind = behind && active.is_some();
        self.coming = if active.is_none() { coming } else { None };
    }

    /// ホストのウィンドウのフォーカスが変わった。
    ///
    /// # 契約
    /// - 後: フォーカスの印は `focused`。活性のウィンドウは変えない @kani(user_activation_changes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 真偽はどちらでも
    #[flux_rs::spec(fn(&mut Self, bool))]
    pub(in crate::win::user32) const fn set_focused(&mut self, focused: bool) {
        self.replace(focused, self.active, self.behind, self.coming);
    }

    /// 覚え終わったウィンドウを活性にして前面にする。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは `noted` のもので前面 @kani(user_activation_changes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Noted))]
    pub(in crate::win::user32) const fn activate(&mut self, noted: Noted) {
        self.replace(self.focused, Some(noted.hwnd()), false, None);
    }

    /// 覚え終わったウィンドウを活性にするが、前面は他のアプリのままにする。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは `noted` のもので、前面でない @kani(user_activation_changes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Noted))]
    pub(in crate::win::user32) const fn activate_behind(&mut self, noted: Noted) {
        self.replace(self.focused, Some(noted.hwnd()), true, None);
    }

    /// 活性のウィンドウを前面にする。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは変えず、前面にする @kani(user_activation_changes)
    /// - 変える: self
    pub(in crate::win::user32) const fn bring_front(&mut self) {
        self.replace(self.focused, self.active, false, self.coming);
    }

    /// 活性のウィンドウを無くす。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは無い @kani(user_activation_changes)
    /// - 変える: self
    pub(in crate::win::user32) const fn deactivate(&mut self) {
        self.replace(self.focused, None, false, self.coming);
    }

    /// 他のアプリが前面で、このアプリに活性のウィンドウも前面へ来る途中のウィンドウも無いか。
    ///
    /// # 契約
    /// - 後: ホストのフォーカスがあり、活性のウィンドウも前面へ来る途中のウィンドウも無ければ真 @test(sake::guests otherwin::the_default_host_matches_windows) @kani(user_activation_changes)
    #[must_use]
    pub const fn other_app_front(&self) -> bool {
        self.focused && self.active.is_none() && self.coming.is_none()
    }

    /// 前面へ来る途中のウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 途中のウィンドウが無ければ `None`
    /// - 後: 別のスレッドが前面にし、持ち主のスレッドがまだ活性にしていないウィンドウ @kani(user_activation_changes)
    #[must_use]
    pub const fn coming(&self) -> Option<Hwnd> {
        self.coming
    }

    /// 別のスレッドが `hwnd` を前面にした (持ち主のスレッドは後で活性にする)。
    ///
    /// # 契約
    /// - 前: [`Activation::other_app_front`] @caller
    /// - 後: 途中のウィンドウは `hwnd` で、活性のウィンドウは変えない @kani(user_activation_changes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub(in crate::win::user32) const fn announce(&mut self, hwnd: Hwnd) {
        self.replace(self.focused, self.active, self.behind, Some(hwnd));
    }

    /// ウィンドウ `hwnd` が無くなるので、前面へ来る途中なら取り消す。
    ///
    /// # 契約
    /// - 後: 途中のウィンドウが `hwnd` なら無くなり、他は変えない @kani(user_activation_changes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub(in crate::win::user32) const fn withdraw(&mut self, hwnd: Hwnd) {
        let coming = self.coming;
        let gone = match coming {
            Some(coming) => coming.0 == hwnd.0,
            None => false,
        };
        if gone {
            self.replace(self.focused, self.active, self.behind, None);
        }
    }
}
