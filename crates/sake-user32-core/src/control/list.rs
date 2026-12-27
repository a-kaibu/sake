//! ComboBox の一覧 (CB_*)。
//!
//! Windows 実機 (guest/dxmenu.golden の combo) で測った規則。

#[cfg(test)]
mod tests;

use core::cmp::Ordering;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::cases::User32Case;

/// CB_ERR。
const CB_ERR: u32 = u32::MAX;

/// コンボボックスの一覧。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct List {
    /// 項目 (一覧の順)。
    items: Vec<Vec<u8>>,
    /// 並びの順に入れるか (CBS_SORT)。
    sorted: bool,
    /// 選んだ項目の位置。
    selected: Option<usize>,
}

impl List {
    /// 空の一覧。
    ///
    /// # 契約
    /// - 後: 項目も選びも無い一覧 @test(a_sorted_list_inserts_in_order)
    #[must_use]
    pub const fn new(sorted: bool) -> List {
        List { items: Vec::new(), sorted, selected: None }
    }

    /// 並びの順に入れる (CBS_SORT) か。
    ///
    /// # 契約
    /// - 後: [`List::new`] に渡した値 @test(a_sorted_list_inserts_like_a_stable_sort)
    #[must_use]
    pub const fn sorted(&self) -> bool {
        self.sorted
    }

    /// 項目の文字 (一覧の順) と、選んだ項目か。
    ///
    /// # 契約
    /// - 後: 全ての項目を一覧の順に、選んだ項目だけ真を付けて @test(a_sorted_list_inserts_like_a_stable_sort)
    pub fn choices(&self) -> impl Iterator<Item = (&[u8], bool)> {
        self.items.iter().enumerate().map(|(at, text)| (&text[..], self.selected == Some(at)))
    }

    /// 項目の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 項目の数 @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub fn count(&self) -> Option<u32> {
        u32::try_from(self.items.len()).ok()
    }

    /// 文字 `text` を入れ、その位置を返す。`order` は並びの順。
    ///
    /// # 契約
    /// - 拒む: 並びの順を決められないか、同じ順で綴りの違う項目があれば `ComboUnsortedText`、選んだ項目があるときに前へ入れるなら `ComboInsertBeforeSelection`
    ///   (どちらも Windows で測っていない)
    /// - 後: 並べる一覧なら、`text` 以下の項目の後、他は終わりに入れた位置 @test(a_sorted_list_inserts_in_order) @test(sake::guests dxmenu::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(a_sorted_list_inserts_in_order)
    #[flux_rs::spec(fn<F>(&mut Self, Vec<u8>, F) -> Result<usize, User32Case>)]
    pub fn add<F: Fn(&[u8], &[u8]) -> Option<Ordering>>(&mut self, text: Vec<u8>, order: F) -> Result<usize, User32Case> {
        let mut place = self.items.len();
        if self.sorted {
            place = 0;
            for item in &self.items {
                match order(item, &text).ok_or(User32Case::ComboUnsortedText)? {
                    Ordering::Less => place = place.saturating_add(1),
                    Ordering::Equal if *item == text => place = place.saturating_add(1),
                    Ordering::Equal => return Err(User32Case::ComboUnsortedText),
                    Ordering::Greater => {}
                }
            }
        }
        if self.selected.is_some_and(|selected| place <= selected) {
            return Err(User32Case::ComboInsertBeforeSelection);
        }
        self.items.insert(place, text);
        Ok(place)
    }

    /// 番号 `index` (メッセージの wParam) の項目の位置。
    ///
    /// # 契約
    /// - 拒む: 一覧の外の番号 (-1 も) なら `None`
    /// - 後: 項目の位置 @test(a_sorted_list_inserts_in_order)
    fn place(&self, index: u32) -> Option<usize> {
        usize::try_from(index).ok().filter(|index| *index < self.items.len())
    }

    /// 番号 `index` の項目の文字。
    ///
    /// # 契約
    /// - 拒む: 一覧の外の番号なら `None`
    /// - 後: 項目の文字 @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[must_use]
    pub fn item(&self, index: u32) -> Option<&[u8]> {
        self.items.get(self.place(index)?).map(Vec::as_slice)
    }

    /// 番号 `index` の項目を選ぶ。-1 は選びを解き、他の一覧の外の番号は選びを変えない。
    ///
    /// # 契約
    /// - 拒む: 一覧の外の番号なら偽
    /// - 後: 項目を選んで真、-1 なら選びを解いて偽 @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub fn select(&mut self, index: u32) -> bool {
        let place = self.place(index);
        if place.is_some() || index == CB_ERR {
            self.selected = place;
        }
        place.is_some()
    }

    /// 選んだ項目の番号。
    ///
    /// # 契約
    /// - 拒む: 選んでいなければ `None`
    /// - 後: 選んだ項目の番号 @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[must_use]
    pub fn selected(&self) -> Option<u32> {
        self.selected.and_then(|index| u32::try_from(index).ok())
    }

    /// 選んだ項目の文字と終わりの NUL。選んでいなければ空の文字。
    ///
    /// # 契約
    /// - 後: 中の Edit への WM_SETTEXT で渡す文字 @test(a_sorted_list_inserts_like_a_stable_sort) @test(sake::guests dlgfocus::the_default_host_matches_windows)
    #[must_use]
    pub fn chosen_text(&self) -> Vec<u8> {
        let mut text = self.selected.and_then(|index| self.items.get(index)).cloned().absent_default(Absent::Unset);
        text.push(0);
        text
    }
}
