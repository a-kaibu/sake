//! メニューの項目を名指しで押す。

use super::{Action, Pressed, Refused, Screen, Target};

impl Screen {
    /// 番号 `serial` の項目を押す。項目でなければ `None`。
    ///
    /// 下の一覧のある項目は開き、ほかは開いた一覧を閉じて動作を送る。
    pub(super) fn press_menu(&mut self, serial: u32) -> Option<Result<Pressed, Refused>> {
        let Some(at) = self.menus.find(serial) else {
            return (!self.menus.open.is_empty()).then_some(Err(Refused::MenuOpen));
        };
        let item = self.menus.items.get(&at)?;
        let (usable, submenu, action, target) = (item.usable, item.submenu, item.action, item.target);
        if !usable || !self.menus.reachable(at) {
            return Some(Err(Refused::NotPressable));
        }
        if submenu.is_some() {
            self.menus.expand(at);
            return Some(Ok(Pressed::Nothing));
        }
        self.menus.open.clear();
        Some(Ok(match (action, target) {
            (0, _) => Pressed::Nothing,
            (action, 0) => Pressed::Chain { action: Action(action), sender: at },
            (action, target) => Pressed::Send { target: Target(target), action: Action(action), sender: at },
        }))
    }

    /// 開いたメニューの、区切りを除いて上から `index` 番目の項目を押す。
    ///
    /// # 契約
    /// - 拒む: 開いたメニューが無いか、項目が無ければ `NotPressable`
    pub fn choose_menu(&mut self, index: u32) -> Result<Pressed, Refused> {
        let menu = self.menus.open.last().and_then(|menu| self.menus.menus.get(menu)).ok_or(Refused::NotPressable)?;
        let mut shown = Vec::new();
        for at in &menu.items {
            if let Some(item) = self.menus.items.get(at).filter(|item| !item.separator) {
                shown.push(item.serial);
            }
        }
        let serial = usize::try_from(index).ok().and_then(|index| shown.get(index).copied()).ok_or(Refused::NotPressable)?;
        self.press_menu(serial).ok_or(Refused::NotPressable)?
    }

    /// 出ている窓のうち一番前のものの中身 (キーウィンドウ)。
    #[must_use]
    pub fn front(&self) -> Option<u64> {
        let mut front: Option<&super::Window> = None;
        for window in self.windows.values() {
            if window.visible && window.keyable && front.is_none_or(|held| held.depth() < window.depth()) {
                front = Some(window);
            }
        }
        front.map(|window| window.content)
    }
}

#[cfg(test)]
mod tests;
