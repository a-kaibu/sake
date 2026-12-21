//! 前面と活性のウィンドウ。
//!
//! 欄は隠し、変えるのはここの方法だけにする。どの変え方でも、前面のウィンドウが変われば版 ([`Activation::epoch`]) が進むので、
//! 前面であることに結び付いた資源 (DirectInput の DISCL_FOREGROUND の取得) は、覚えた版と比べるだけで、間に前面を失ったことを
//! 取りこぼさずに知る。

use crate::win::user32::Hwnd;

/// 前面と活性のウィンドウ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activation {
    /// ホストのウィンドウがフォーカスを持つ (このアプリが前面になれる)。
    focused: bool,
    /// 活性のウィンドウ (このプロセスの)。
    active: Option<Hwnd>,
    /// 活性のウィンドウが前面でない (他のアプリが前面のまま。Windows 実機: SetWindowPos で見せた
    /// ウィンドウは、SetForegroundWindow まで前面にならない)。
    behind: bool,
    /// 前面のウィンドウが変わった回数。
    epoch: u64,
}

impl Default for Activation {
    fn default() -> Activation {
        Activation { focused: true, active: None, behind: false, epoch: 0 }
    }
}

impl Activation {
    /// ホストのウィンドウがフォーカスを持つか。
    ///
    /// # 契約
    /// - 後: ホストのウィンドウがフォーカスを持つか @kani(user_activation_epoch)
    #[must_use]
    pub const fn focused(&self) -> bool {
        self.focused
    }

    /// 活性のウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 活性のウィンドウが無ければ `None`
    /// - 後: 活性のウィンドウ @kani(user_activation_epoch)
    #[must_use]
    pub const fn active(&self) -> Option<Hwnd> {
        self.active
    }

    /// 活性のウィンドウが前面でないか。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウがあるのに他のアプリが前面のままか @kani(user_activation_epoch)
    #[must_use]
    pub const fn behind(&self) -> bool {
        self.behind
    }

    /// 前面のウィンドウ (このプロセスの)。
    ///
    /// # 契約
    /// - 拒む: ホストのウィンドウがフォーカスを持たないか、活性のウィンドウが無いか前面でなければ `None`
    /// - 後: 活性のウィンドウ @kani(user_activation_epoch)
    #[must_use]
    pub const fn foreground(&self) -> Option<Hwnd> {
        if self.focused && !self.behind { self.active } else { None }
    }

    /// 前面のウィンドウの版。
    ///
    /// # 契約
    /// - 後: 前面のウィンドウが変わるたびに進む数 @kani(user_activation_epoch)
    ///
    /// 篩型で絞らない: 版はどの値でも (読むだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    /// 前面と活性を替え、前面のウィンドウが変われば版を進める (全ての変え方がここを通る)。
    ///
    /// # 契約
    /// - 後: 欄は渡した値で、`behind` は活性のウィンドウがあるときだけ真になりうる。[`Activation::foreground`] が変われば版は一つ進み、他は変わらない @kani(user_activation_epoch)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルと真偽はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, bool, Option<Hwnd>, bool))]
    fn replace(&mut self, focused: bool, active: Option<Hwnd>, behind: bool) {
        let before = self.foreground();
        self.focused = focused;
        self.active = active;
        self.behind = behind && active.is_some();
        if self.foreground() != before {
            self.epoch = self.epoch.wrapping_add(1);
        }
    }

    /// ホストのウィンドウのフォーカスが変わった。
    ///
    /// # 契約
    /// - 後: フォーカスの印は `focused`。活性のウィンドウは変えない @kani(user_activation_epoch)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 真偽はどちらでも
    #[flux_rs::spec(fn(&mut Self, bool))]
    pub(in crate::win::user32) fn set_focused(&mut self, focused: bool) {
        self.replace(focused, self.active, self.behind);
    }

    /// `hwnd` を活性にして前面にする。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは `hwnd` で前面 @kani(user_activation_epoch)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub(in crate::win::user32) fn activate(&mut self, hwnd: Hwnd) {
        self.replace(self.focused, Some(hwnd), false);
    }

    /// `hwnd` を活性にするが、前面は他のアプリのままにする。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは `hwnd` で、前面でない @kani(user_activation_epoch)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub(in crate::win::user32) fn activate_behind(&mut self, hwnd: Hwnd) {
        self.replace(self.focused, Some(hwnd), true);
    }

    /// 活性のウィンドウを前面にする。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは変えず、前面にする @kani(user_activation_epoch)
    /// - 変える: self
    pub(in crate::win::user32) fn bring_front(&mut self) {
        self.replace(self.focused, self.active, false);
    }

    /// 活性のウィンドウを無くす。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは無い @kani(user_activation_epoch)
    /// - 変える: self
    pub(in crate::win::user32) fn deactivate(&mut self) {
        self.replace(self.focused, None, false);
    }
}
