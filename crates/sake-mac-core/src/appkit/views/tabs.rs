//! `NSTabView` と `NSTabViewItem`。動きは macOS の記録 (kikizake `mac/objc/golden/appkit-boxes.stdout`)。
//!
//! 選んでいる項目の部品だけが、タブの下の部品になる。初めに入れた項目が選ばれ、前に差し込んでも選んだ項目は変わらない。

use super::{Child, Kind, Screen};

/// `NSTabViewItem`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabItem {
    /// 見出しの、画面の木の番号。
    pub serial: u32,
    /// `label`。
    pub label: Vec<u16>,
    /// 項目の中身の部品 (作る前は 0)。
    pub view: u64,
}

impl Screen {
    /// `at` の項目。初めて聞くときに作る。
    ///
    /// # 契約
    /// - 後: 同じ番地には同じ番号の項目 @test(sake-mac-core appkit::views::tabs::tests::only_the_selected_page_is_in_the_window)
    pub fn tab_item(&mut self, at: u64) -> &mut TabItem {
        if !self.tab_items.contains_key(&at) {
            let serial = self.number();
            self.tab_items.insert(at, TabItem { serial, label: Vec::new(), view: 0 });
        }
        self.tab_items.entry(at).or_default()
    }

    /// タブ `tabs` の項目と、選んでいる項目。タブでなければ `None`。
    ///
    /// # 契約
    /// - 後: 選んでいる項目は項目の一つ @test(sake-mac-core appkit::views::tabs::tests::only_the_selected_page_is_in_the_window)
    #[must_use]
    pub fn tabs(&self, tabs: u64) -> Option<(&[u64], Option<u64>)> {
        match self.views.get(&tabs).map(|view| &view.kind) {
            Some(Kind::Tabs { items, selected, .. }) => Some((items, *selected)),
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) | None => None,
        }
    }

    /// `insertTabViewItem:atIndex:`。タブでない、中身の部品が無いか他に入っている、もう入っている項目、範囲の外の番号は `false`。
    ///
    /// # 契約
    /// - 後: 初めの項目は選ばれる @test(sake-mac-core appkit::views::tabs::tests::only_the_selected_page_is_in_the_window)
    /// - 拒む: 入っている項目と範囲の外 @test(sake-mac-core appkit::views::tabs::tests::only_the_selected_page_is_in_the_window)
    pub fn insert_tab(&mut self, tabs: u64, placing: Placing) -> bool {
        let Placing { item, index } = placing;
        let taken = self.views.keys().any(|&at| self.tabs(at).is_some_and(|(items, _)| items.contains(&item)));
        let page = self.tab_item(item).view;
        let loose = self.views.get(&page).is_some_and(|view| view.parent.is_none());
        let Some(Kind::Tabs { items, selected, .. }) = self.views.get_mut(&tabs).map(|view| &mut view.kind) else { return false };
        if taken || !loose || index > items.len() {
            return false;
        }
        items.insert(index, item);
        if selected.is_none() {
            *selected = Some(item);
            return self.add(Child { parent: tabs, child: page });
        }
        true
    }

    /// `selectTabViewItemAtIndex:`。前の項目の部品は外れ、その中の入力先は無くなる。範囲の外は `false`。
    ///
    /// # 契約
    /// - 後: 下の部品は選んだ項目のものだけ @test(sake-mac-core appkit::views::tabs::tests::only_the_selected_page_is_in_the_window)
    pub fn select_tab(&mut self, tabs: u64, index: usize) -> bool {
        let Some((items, last)) = self.tabs(tabs) else { return false };
        let Some(&next) = items.get(index) else { return false };
        if last == Some(next) {
            return true;
        }
        let old = last.and_then(|item| self.tab_items.get(&item)).map(|item| item.view);
        if let Some(old) = old {
            if self.focus.is_some_and(|focus| self.holds(old, focus)) {
                self.focus = None;
            }
            if let Some(view) = self.views.get_mut(&old) {
                view.parent = None;
            }
            if let Some(view) = self.views.get_mut(&tabs) {
                view.subviews.retain(|&below| below != old);
            }
        }
        if let Some(Kind::Tabs { selected, .. }) = self.views.get_mut(&tabs).map(|view| &mut view.kind) {
            *selected = Some(next);
        }
        let page = self.tab_item(next).view;
        self.add(Child { parent: tabs, child: page })
    }

    /// 画面の木の番号 `serial` の見出しの、タブとその中の番号。
    pub(super) fn heading(&self, serial: u32) -> Option<(u64, usize)> {
        let item = self.tab_items.iter().find(|(_, item)| item.serial == serial).map(|(&at, _)| at)?;
        self.views.keys().find_map(|&tabs| self.tabs(tabs).and_then(|(items, _)| items.iter().position(|&found| found == item)).map(|index| (tabs, index)))
    }
}

/// 入れる項目と、入れる番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placing {
    /// `NSTabViewItem`。
    pub item: u64,
    /// 何番目に入れるか。
    pub index: usize,
}

#[cfg(test)]
mod tests;
