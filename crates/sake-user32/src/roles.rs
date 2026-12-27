//! ウィンドウの役割の表。
//!
//! 多くのウィンドウはゲストのクラス ([`Role::Guest`]) なので、ウィンドウごとの記録に置かず、他の役割だけをウィンドウをキーにした表に覚える。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake::win::args::Hwnd;

use crate::Role;

/// ゲストのクラスでないウィンドウと、その役割。
#[derive(Debug, Default, Save)]
pub struct Roles(#[save(1)] BTreeMap<Hwnd, Role>);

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
