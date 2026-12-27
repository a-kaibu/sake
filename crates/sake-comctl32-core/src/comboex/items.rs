//! 項目の並びと選び。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// 項目一つ (COMBOBOXEXITEMW)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Item {
    /// 文字 (終わりの NUL は無い)。
    pub text: Vec<u16>,
    /// iImage。
    pub image: i32,
    /// iSelectedImage。
    pub selected_image: i32,
    /// iIndent。
    pub indent: i32,
    /// lParam。
    pub lparam: u32,
}

/// 項目の並びと選び。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Items {
    /// 項目。
    pub items: Vec<Item>,
    /// 選んだ項目の番号。
    pub selected: Option<usize>,
}

impl Items {
    /// 終わりに足して番号を返す。`index` は -1 か項目の数。
    ///
    /// # 契約
    /// - 拒む: 他の番号と、数が 31 ビットに収まらないときは `None` で何も変えない
    /// - 後: 終わりに足して、その番号 @test(items_are_appended_and_chosen)
    pub fn append(&mut self, index: u32, item: Item) -> Option<u32> {
        let count = u32::try_from(self.items.len()).ok().filter(|count| i32::try_from(*count).is_ok())?;
        if index != u32::MAX && index != count {
            return None;
        }
        self.items.push(item);
        Some(count)
    }

    /// `index` 番目の項目を選んで、その文字を返す。
    ///
    /// # 契約
    /// - 拒む: 無い番号は `None` で何も変えない
    /// - 後: 選びが `index` @test(items_are_appended_and_chosen)
    pub fn choose(&mut self, index: u32) -> Option<&[u16]> {
        let at = usize::try_from(index).ok()?;
        let found = self.items.get(at)?;
        self.selected = Some(at);
        Some(&found.text)
    }

    /// CB_GETCURSEL の答え。
    ///
    /// # 契約
    /// - 後: 選んだ番号、選んでいなければ CB_ERR @test(items_are_appended_and_chosen)
    #[must_use]
    pub fn current(&self) -> u32 {
        self.selected.and_then(|at| u32::try_from(at).ok()).absent(Absent::Unset, u32::MAX)
    }

    /// 全ての項目を取り除いて返す。
    ///
    /// # 契約
    /// - 後: 項目も選びも無い @test(items_are_appended_and_chosen)
    pub fn clear(&mut self) -> Vec<Item> {
        self.selected = None;
        core::mem::take(&mut self.items)
    }
}
