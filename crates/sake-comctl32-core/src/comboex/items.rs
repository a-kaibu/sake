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

impl Item {
    /// CBEM_SETITEMW の欄を置く。
    ///
    /// # 契約
    /// - 後: 渡した欄だけ替わる @test(only_given_fields_change)
    pub fn apply(&mut self, change: Change) {
        let Change { text, image, selected_image, indent, lparam } = change;
        if let Some(text) = text {
            self.text = text;
        }
        if let Some(image) = image {
            self.image = image;
        }
        if let Some(selected) = selected_image {
            self.selected_image = selected;
        }
        if let Some(indent) = indent {
            self.indent = indent;
        }
        if let Some(lparam) = lparam {
            self.lparam = lparam;
        }
    }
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

/// 値の無い画像。親に CBEN_GETDISPINFOW で尋ねる (I_IMAGECALLBACK)。
pub const IMAGE_CALLBACK: i32 = -1;

/// CBEM_SETITEMW が項目 -1 (選びの欄) に置く欄。`None` の欄は変えない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// 文字。
    pub text: Option<Vec<u16>>,
    /// iImage。
    pub image: Option<i32>,
    /// iSelectedImage。
    pub selected_image: Option<i32>,
    /// iIndent。
    pub indent: Option<i32>,
    /// lParam。
    pub lparam: Option<u32>,
}

/// 項目 -1 の欄 (guest/comboex.golden の setitem と fresh)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Edited {
    /// 最後に置いた文字。一度も置いていなければ `None`。
    pub text: Option<Vec<u16>>,
    /// iImage。
    pub image: i32,
    /// iSelectedImage。
    pub selected_image: i32,
    /// iIndent。
    pub indent: i32,
    /// lParam。
    pub lparam: u32,
}

impl Edited {
    /// 欄を置いて、Edit に書き直す文字を返す。置いた文字があれば、この呼び出しが文字を置かなくても書き直し、
    /// 渡していない画像は [`IMAGE_CALLBACK`] に戻る。
    ///
    /// # 契約
    /// - 後: 置いた文字があればそれを返し、画像は渡した値か [`IMAGE_CALLBACK`]、無ければ渡した欄だけ替わる @test(a_stored_text_is_written_back)
    pub fn change(&mut self, change: Change) -> Option<&[u16]> {
        if let Some(text) = change.text {
            self.text = Some(text);
        }
        if self.text.is_some() {
            (self.image, self.selected_image) = (IMAGE_CALLBACK, IMAGE_CALLBACK);
        }
        if let Some(image) = change.image {
            self.image = image;
        }
        if let Some(selected) = change.selected_image {
            self.selected_image = selected;
        }
        if let Some(indent) = change.indent {
            self.indent = indent;
        }
        if let Some(lparam) = change.lparam {
            self.lparam = lparam;
        }
        self.text.as_deref()
    }
}
