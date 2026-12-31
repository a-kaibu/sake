//! ダイアログの普通の一覧 (LISTBOX、所有者描画でない・並べない) の状態と操作。値は Windows 実機 (guest/listplain.golden) で測った。
//!
//! 選んだ項目より前を足し引きすると選びはずれ、選んだ項目を消すと選びは無くなる。LB_SETCURSEL とキーは選んだ項目が見えるように
//! 先頭を動かし、削除は入り切るように先頭を戻す。

mod bar;
mod control;
mod scene;
#[cfg(test)]
mod tests;

use core::cmp::Ordering;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

pub use bar::{Scrolled, Thumb, bar_paint, scroll_bar, thumb};
pub use control::{Press, Standard};
pub use scene::{Row, Scene, Stroke, bar_area, has_bar, item_rect, point_row, relative_area, strokes, with_bar};

/// 一覧の項目。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Item {
    /// 文字。
    pub text: Vec<u8>,
    /// LB_SETITEMDATA の値。
    pub data: u32,
}

/// 見える行の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows(pub usize);

/// 一行の高さ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line(pub u32);

/// 一覧を動かすキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// VK_UP・VK_LEFT。
    Up,
    /// VK_DOWN・VK_RIGHT。
    Down,
    /// VK_PRIOR。
    PageUp,
    /// VK_NEXT。
    PageDown,
    /// VK_HOME。
    Home,
    /// VK_END。
    End,
}

impl Key {
    /// 仮想キー `vk` の動かし方。
    ///
    /// # 契約
    /// - 拒む: 一覧を動かさないキーは `None`
    /// - 後: 矢印と改ページと端のキー @test(virtual_keys_move_the_list)
    #[must_use]
    pub const fn from_vk(vk: u32) -> Option<Key> {
        match vk {
            0x21 => Some(Key::PageUp),
            0x22 => Some(Key::PageDown),
            0x23 => Some(Key::End),
            0x24 => Some(Key::Home),
            0x25 | 0x26 => Some(Key::Up),
            0x27 | 0x28 => Some(Key::Down),
            _ => None,
        }
    }
}

/// 項目の並びと、選びと、先頭の項目。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct ListBox {
    /// 項目 (上から)。
    items: Vec<Item>,
    /// 選んだ項目。
    selected: Option<usize>,
    /// 一番上に見える項目。
    top: usize,
}

impl ListBox {
    /// 項目 (上から)。
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// 選んだ項目。
    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 一番上に見える項目。
    #[must_use]
    pub const fn top(&self) -> usize {
        self.top
    }

    /// フォーカスの印を置く項目: 選んだ項目、無ければ一番上の行。
    ///
    /// # 契約
    /// - 後: 選びか先頭 @test(the_marked_row_follows_the_selection)
    #[must_use]
    pub fn marked(&self) -> usize {
        self.selected.absent(Absent::Unset, self.top)
    }

    /// 番号 `at` (`None` は終わり) に `text` を足し、足した番号を返す。
    ///
    /// # 契約
    /// - 拒む: 項目の数を超える番号は `None`
    /// - 後: 足した番号。選んだ項目は同じ項目のまま @test(insertion_keeps_the_selected_item)
    /// - 失敗: 何も変えない @test(insertion_keeps_the_selected_item)
    #[flux_rs::spec(fn(&mut Self, Option<usize>, Vec<u8>) -> Option<usize>)]
    pub fn insert(&mut self, at: Option<usize>, text: Vec<u8>) -> Option<usize> {
        let at = match at {
            Some(at) if at > self.items.len() => return None,
            Some(at) => at,
            None => self.items.len(),
        };
        self.items.insert(at, Item { text, data: 0 });
        self.selected = self.selected.map(|chosen| if chosen >= at { chosen.saturating_add(1) } else { chosen });
        Some(at)
    }

    /// 番号 `at` の項目を消し、残りの数を返す。
    ///
    /// # 契約
    /// - 拒む: 無い番号は `None`
    /// - 後: 消して残りの数。消した項目の選びは無くなり、後ろの選びはずれ、先頭は入り切る所まで戻る @test(deletion_keeps_or_drops_the_selection)
    /// - 失敗: 何も変えない @test(deletion_keeps_or_drops_the_selection)
    #[flux_rs::spec(fn(&mut Self, usize, Rows) -> Option<usize>)]
    pub fn delete(&mut self, at: usize, Rows(rows): Rows) -> Option<usize> {
        if at >= self.items.len() {
            return None;
        }
        self.items.remove(at);
        self.selected = self.selected.and_then(|chosen| match chosen.cmp(&at) {
            Ordering::Less => Some(chosen),
            Ordering::Equal => None,
            Ordering::Greater => Some(chosen.saturating_sub(1)),
        });
        self.top = self.top.min(self.items.len().saturating_sub(rows));
        Some(self.items.len())
    }

    /// 全ての項目を消す。
    pub fn clear(&mut self) {
        self.items.clear();
        self.selected = None;
        self.top = 0;
    }

    /// 番号 `at` の項目のデータを替える。
    ///
    /// # 契約
    /// - 拒む: 無い番号は偽
    /// - 後: データを替えて真 @test(data_belongs_to_an_item)
    #[flux_rs::spec(fn(&mut Self, usize, u32) -> bool)]
    pub fn set_data(&mut self, at: usize, data: u32) -> bool {
        match self.items.get_mut(at) {
            Some(item) => {
                item.data = data;
                true
            }
            None => false,
        }
    }

    /// 項目 `chosen` を選び (`None` は選びを無くす)、見える所まで先頭を動かす。`rows` は見える行の数。
    ///
    /// # 契約
    /// - 拒む: 無い番号は偽
    /// - 後: 選んで真。選んだ項目は見える @test(the_selected_item_is_visible)
    /// - 失敗: 何も変えない @test(the_selected_item_is_visible)
    #[flux_rs::spec(fn(&mut Self, Option<usize>, usize) -> bool)]
    pub fn select(&mut self, chosen: Option<usize>, rows: usize) -> bool {
        if chosen.is_some_and(|at| at >= self.items.len()) {
            return false;
        }
        self.selected = chosen;
        if let Some(at) = chosen {
            let lowest = at.saturating_add(1).saturating_sub(rows.max(1));
            self.top = self.top.clamp(lowest, at);
        }
        true
    }

    /// キー `key` が移る先。項目が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 空の一覧は `None`
    /// - 後: 端で止まる番号。改ページは先に見える端へ、端にいれば一画面分先へ @test(keys_stay_inside_the_list)
    #[must_use]
    #[flux_rs::spec(fn(&Self, Key, usize) -> Option<usize>)]
    pub fn moved(&self, key: Key, rows: usize) -> Option<usize> {
        let last = self.items.len().checked_sub(1)?;
        let from = self.marked();
        let page = rows.max(2).saturating_sub(1);
        let to = match key {
            Key::Up => self.selected.map(|at| at.saturating_sub(1)).absent(Absent::Unset, 0),
            Key::Down => self.selected.map(|at| at.saturating_add(1)).absent(Absent::Unset, 0),
            Key::Home => 0,
            Key::End => last,
            Key::PageUp if from > self.top => self.top,
            Key::PageUp => from.saturating_sub(page),
            Key::PageDown if from < self.top.saturating_add(page) => self.top.saturating_add(page),
            Key::PageDown => from.saturating_add(page),
        };
        Some(to.min(last))
    }

    /// 字 `typed` で始まる、印の次から一周して最初の項目 (大文字と小文字は区別しない)。
    ///
    /// # 契約
    /// - 拒む: 当たりが無ければ `None`
    /// - 後: 当たる項目の番号 @test(a_typed_letter_finds_the_next_item)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u8) -> Option<usize>)]
    pub fn found(&self, typed: u8) -> Option<usize> {
        let count = self.items.len();
        let start = self.selected.map(|at| at.saturating_add(1)).absent(Absent::Unset, 0);
        (start..count).chain(0..start.min(count)).find(|at| self.items.get(*at).and_then(|item| item.text.first()).is_some_and(|first| first.eq_ignore_ascii_case(&typed)))
    }

    /// クライアントの高さ `y` の行にある項目。
    ///
    /// # 契約
    /// - 拒む: 項目の無い所は `None`
    /// - 後: その行の項目 @test(a_row_maps_back_to_its_item)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32, Line) -> Option<usize>)]
    pub fn at(&self, y: u32, Line(height): Line) -> Option<usize> {
        let row = usize::try_from(y.checked_div(height)?).ok()?;
        let at = self.top.saturating_add(row);
        (at < self.items.len()).then_some(at)
    }
}
