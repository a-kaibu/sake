//! ウィンドウの役割の表。
//!
//! 多くのウィンドウはゲストのクラス ([`Role::Guest`]) なので、ウィンドウごとの記録に置かず、他の役割だけをウィンドウをキーにした表に覚える。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake::win::args::Hwnd;

use crate::{Encoding, Family, Role, User, Window, inherited};

/// 作るウィンドウの、窓の表の外に覚えるもの。
#[derive(Debug)]
pub(crate) struct Birth {
    /// 役割。
    pub role: Role,
    /// クラスが決めた追加のバイトの数。
    pub extra: usize,
    /// 親から受け継いで UI の状態を隠す。
    pub cues: sake_user32_core::marks::Cues,
    /// WM_SIZE と WM_MOVE を見せるときに送る。
    pub size_pending: bool,
}

impl From<Role> for Birth {
    fn from(role: Role) -> Self {
        Self { role, extra: 0, cues: sake_user32_core::marks::Cues::default(), size_pending: false }
    }
}

impl Role {
    /// 自分で非クライアントの棒を描くコントロールか。
    ///
    /// # 契約
    /// - 後: 引き継いだ欄と普通の一覧は真 @test(sake::guests listplain::the_default_host_matches_windows)
    pub(crate) const fn draws_bars(&self) -> bool {
        matches!(self, Self::Derived(_) | Self::Control(super::control::Control { kind: super::control::Kind::ListBox { .. }, .. }))
    }
}

/// ゲストのクラスでないウィンドウと、その役割。
#[derive(Debug, Default, Save)]
pub struct Roles(BTreeMap<Hwnd, Role>);

impl Roles {
    /// `hwnd` の役割。
    ///
    /// # 契約
    /// - 後: [`Roles::put`] で置いた役割。置いていなければ [`Role::Guest`] @test(the_roles_follow_a_map)
    #[must_use]
    pub fn of(&self, hwnd: Hwnd) -> &Role {
        self.0.get(&hwnd).absent(Absent::NotFound, &Role::Guest)
    }

    /// `hwnd` の役割の状態を変えるために借りる。
    ///
    /// # 契約
    /// - 拒む: ゲストのクラスのウィンドウ (状態が無い) は `None`
    /// - 後: 置いた役割 @test(the_roles_follow_a_map)
    #[must_use]
    pub fn of_mut(&mut self, hwnd: Hwnd) -> Option<&mut Role> {
        self.0.get_mut(&hwnd)
    }

    /// `hwnd` の役割を `role` にする。[`Role::Guest`] にすると覚えを外す。
    ///
    /// # 契約
    /// - 後: `hwnd` の役割だけが `role` になる @test(the_roles_follow_a_map)
    pub fn put(&mut self, hwnd: Hwnd, role: Role) {
        if role == Role::Guest {
            self.0.remove(&hwnd);
        } else {
            self.0.insert(hwnd, role);
        }
    }
}

impl sake_user32_core::scrollread::Controls for Roles {
    fn range(&self, hwnd: Hwnd) -> Option<sake_user32_core::scroll::Range> {
        let Role::Control(control) = self.of(hwnd) else { return None };
        let crate::control::Kind::ScrollBar { ref held, .. } = control.kind else { return None };
        Some(held.range)
    }
}

impl sake_user32_core::childpoint::Controls for Roles {
    fn is_control(&self, hwnd: Hwnd) -> bool {
        matches!(self.of(hwnd), Role::Control(_))
    }

    fn is_group_box(&self, hwnd: Hwnd) -> bool {
        matches!(self.of(hwnd), Role::Control(control) if control.kind == crate::control::Kind::GroupBox)
    }
}

impl User {
    /// `hwnd` に描き直しを待つ領域があるか。
    ///
    /// # 契約
    /// - 後: 無いウィンドウは偽 @test(sake::guests bootdlg::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn dirty(&self, hwnd: Hwnd) -> bool {
        self.paints.get(hwnd).is_some_and(|paint| !paint.update.is_empty())
    }

    /// `hwnd` が WM_PAINT を待っているか: 領域があるか、縮めて空になった描き直しが残る ([`sake_user32_core::update::Update::pending`])。
    ///
    /// # 契約
    /// - 後: 無いウィンドウは偽 @test(sake::guests movedirty::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn awaits_paint(&self, hwnd: Hwnd) -> bool {
        self.paints.get(hwnd).is_some_and(|paint| paint.update.pending())
    }

    /// `hwnd` に WM_ACTIVATE (WA_INACTIVE) が届いた回数。
    ///
    /// # 契約
    /// - 後: 無いウィンドウは `None` @test(sake::guests dinputfg::the_default_host_matches_windows)
    #[must_use]
    pub fn deactivations(&self, hwnd: Hwnd) -> Option<u32> {
        self.windows.get(&hwnd).map(|_| self.marks.deactivations(hwnd))
    }

    /// 最後に `hwnd` が活性でなくなったときのマウスの動きの合計。
    ///
    /// # 契約
    /// - 後: 無いウィンドウは `None` @test(sake::guests dinputfg::the_default_host_matches_windows)
    #[must_use]
    pub fn left(&self, hwnd: Hwnd) -> Option<crate::Moves> {
        self.windows.get(&hwnd).map(|_| self.marks.left(hwnd))
    }

    /// ウィンドウ `hwnd` の手続きの文字種 (クラスを登録した関数の文字種)。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None`
    /// - 後: W 版の関数で作ったダイアログとそのテンプレートの子は W、他はウィンドウのクラスの文字種 @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests dlgwide::the_default_host_matches_windows)
    #[must_use]
    pub fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        let window = self.windows.get(&hwnd)?;
        if self.in_wide_dialog(hwnd, window) || self.inherited.get(&hwnd).is_some_and(inherited::Inherited::made_wide) {
            return Some(Encoding::Wide);
        }
        self.local.classes.get(&window.atom).map(|class| class.encoding)
    }

    /// `window` が W 版の関数で作ったダイアログか、その中のシステムのコントロールか。
    ///
    /// # 契約
    /// - 後: ダイアログなら W 版で作ったか。CreateWindowExW で作ったコントロールは真、他のコントロールは親をたどって答える。他の窓は false @test(sake::guests dlgwide::the_default_host_matches_windows) @test(sake::guests comboshow::the_default_host_matches_windows)
    fn in_wide_dialog(&self, hwnd: Hwnd, window: &Window) -> bool {
        match (self.roles.of(hwnd), window.family) {
            (Role::Control(crate::control::Control { extended: true, .. } | crate::control::Control { made_wide: true, .. }), _) => true,
            (Role::Dialog(modal), _) => modal.wide,
            (Role::Control(_), Family::Child { parent, .. }) => self.windows.get(&parent).is_some_and(|window| self.in_wide_dialog(parent, window)),
            _ => false,
        }
    }
}
