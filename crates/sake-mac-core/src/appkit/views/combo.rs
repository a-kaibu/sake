//! `NSComboBox`。動きは macOS の記録 (kikizake `mac/objc/golden/appkit-combo.stdout`)。
//!
//! 項目を選ぶと欄の文字はその項目になる。文字を入れても選んでいる項目は変わらない。開いた一覧から矢印と Return で選んでも、
//! 動作は送らない。

use super::{Kind, Pressed, Refused, Screen};

/// 一覧の項目。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// 画面の木の番号。
    pub serial: u32,
    /// 足したオブジェクトの番地。
    pub object: u64,
    /// 一覧に見える文字。
    pub text: Vec<u16>,
}

/// 足す項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    /// オブジェクトの番地。
    pub object: u64,
    /// 一覧に見える文字。
    pub text: Vec<u16>,
}

/// 選ぶ欄の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo {
    /// 欄の文字。
    pub value: Vec<u16>,
    /// 一覧の項目。足した順。
    pub items: Vec<Choice>,
    /// 選んでいる項目の番号。
    pub selected: Option<usize>,
    /// `isEditable` (`isSelectable` も同じ)。
    pub editable: bool,
    /// 一覧が開いている。
    pub open: bool,
}

impl Default for Combo {
    /// 作ったばかりの欄は打てて、項目が無い。
    fn default() -> Self {
        Self { value: Vec::new(), items: Vec::new(), selected: None, editable: true, open: false }
    }
}

impl Screen {
    /// `at` の選ぶ欄。
    #[must_use]
    pub fn combo(&self, at: u64) -> Option<&Combo> {
        match self.views.get(&at).map(|view| &view.kind) {
            Some(Kind::Combo { list, .. }) => Some(list),
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => None,
        }
    }

    fn combo_mut(&mut self, at: u64) -> Option<&mut Combo> {
        match self.views.get_mut(&at).map(|view| &mut view.kind) {
            Some(Kind::Combo { list, .. }) => Some(list),
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => None,
        }
    }

    /// `at` の一覧の後ろに項目を足す。選ぶ欄でなければ `false`。
    ///
    /// # 契約
    /// - 後: 項目は足した順で、選んでいる項目と欄の文字は変わらない @test(sake-mac-core appkit::views::combo::tests::choosing_puts_the_item_in_the_field)
    pub fn add_item(&mut self, at: u64, offered: Offered) -> bool {
        if self.combo(at).is_none() {
            return false;
        }
        let serial = self.number();
        let Some(list) = self.combo_mut(at) else { return false };
        list.items.push(Choice { serial, object: offered.object, text: offered.text });
        true
    }

    /// `at` の欄の `index` 番の項目を選ぶ。無い番号は `false`。
    ///
    /// # 契約
    /// - 後: 欄の文字は選んだ項目の文字 @test(sake-mac-core appkit::views::combo::tests::choosing_puts_the_item_in_the_field)
    pub fn choose_item(&mut self, at: u64, index: usize) -> bool {
        let Some(list) = self.combo_mut(at) else { return false };
        let Some(item) = list.items.get(index) else { return false };
        list.value.clone_from(&item.text);
        list.selected = Some(index);
        true
    }

    /// 一覧を開いている欄。
    #[must_use]
    pub(super) fn open_list(&self) -> Option<u64> {
        self.views.keys().copied().find(|&at| self.combo(at).is_some_and(|list| list.open))
    }

    /// 番号 `serial` が開いた一覧の項目か、選ぶ欄なら、押した結果。ほかは `None`。
    ///
    /// # 契約
    /// - 拒む: 一覧が開いている間の、その一覧の項目でないものは `ListOpen`
    /// - 後: 欄を押すと一覧が開き、項目を押すと選んで閉じる @test(sake-mac-core appkit::views::combo::tests::choosing_puts_the_item_in_the_field)
    pub(super) fn press_list(&mut self, serial: u32) -> Option<Result<Pressed, Refused>> {
        if let Some(at) = self.open_list() {
            let index = self.combo(at).and_then(|list| list.items.iter().position(|item| item.serial == serial));
            let Some(index) = index else { return Some(Err(Refused::ListOpen)) };
            let chosen = self.choose_item(at, index);
            if let Some(list) = self.combo_mut(at) {
                list.open = false;
            }
            return Some(if chosen { Ok(Pressed::Nothing) } else { Err(Refused::NotPressable) });
        }
        let at = self.views.iter().find(|(_, view)| view.serial == serial).map(|(&at, _)| at)?;
        let empty = self.combo(at)?.items.is_empty();
        if self.behind_sheet(at) {
            return Some(Err(Refused::BehindSheet));
        }
        // (項目の無い一覧を開く形は測っていない)
        if empty {
            return Some(Err(Refused::NotPressable));
        }
        if let Some(list) = self.combo_mut(at) {
            list.open = true;
        }
        Some(Ok(Pressed::Nothing))
    }
}

#[cfg(test)]
mod tests;
