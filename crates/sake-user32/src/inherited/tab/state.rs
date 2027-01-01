//! タブの状態 ([`super`])。

use sake_save::Save;
use sake_user32_core::tab::{Choice, selection_after_delete, selection_after_insert};

use super::owner::Owner;

/// TCM_GETTOOLTIPS と TCM_SETTOOLTIPS。
pub(super) const TCM_GETTOOLTIPS: u32 = 0x132D;
/// TCM_GETIMAGELIST。
pub(super) const TCM_GETIMAGELIST: u32 = 0x1302;
pub(super) const TCM_SETTOOLTIPS: u32 = 0x132E;

/// 見出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Item {
    /// 文字。
    pub(super) text: Vec<u8>,
    /// 像の番号。
    pub(super) image: u32,
    /// 利用者の値。
    pub(super) param: u32,
}

/// タブの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Tab {
    /// 見出し (並びの順)。
    pub(super) items: Vec<Item>,
    /// 選んだ見出しの位置。
    pub(super) selected: u32,
    /// WM_SETFONT で覚えたフォント (0 は既定のフォント)。
    pub(super) font: u32,
    /// Common-Controls 6 の manifest のあるプロセスのタブか。
    pub(super) themed: bool,
    /// 自分で描くタブの寸法 (TCS_OWNERDRAWFIXED でなければ `None`)。
    pub(super) owner: Option<Owner>,
    /// TCM_SETTOOLTIPS で覚えたツールチップ (0 は無い)。
    pub(super) tooltips: u32,
    /// TCM_SETIMAGELIST で受けた像の一覧 (0 は無い)。
    pub(super) images: u32,
    /// 像の一覧の像の幅と高さ (一覧が無ければ `None`)。
    pub(super) icon: Option<(u32, u32)>,
    /// 最後に描いた見出しの長方形 (クライアント)。描いた後で見出しかフォントが替われば空。
    drawn: Vec<[i32; 4]>,
}

/// 画面の木が読む見出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heading<'a> {
    /// 文字。
    pub(crate) text: &'a [u8],
    /// 選んだ見出しか。
    pub(crate) selected: bool,
    /// 画面に描いた長方形 (クライアント)。描いていなければ `None`。
    pub(crate) at: Option<[i32; 4]>,
}

impl Tab {
    /// 見出しの無いタブ。
    pub(super) fn new(themed: bool, owner: Option<Owner>) -> Self {
        Self { themed, owner, ..Self::default() }
    }

    /// 見出し (並びの順)。
    pub(crate) fn headings(&self) -> impl Iterator<Item = Heading<'_>> {
        (0u32..).zip(&self.items).map(|(at, item)| {
            let drawn = usize::try_from(at).ok().and_then(|at| self.drawn.get(at));
            Heading { text: &item.text, selected: self.selected == at, at: drawn.copied() }
        })
    }

    /// 見出しを `at` 番目の前 (終わりまでの番号) に足す。
    pub(super) fn insert(&mut self, at: usize, item: Item) -> Option<()> {
        let count = u32::try_from(self.items.len()).ok()?;
        let index = u32::try_from(at).ok().filter(|_| at <= self.items.len())?;
        self.selected = selection_after_insert(Choice { count, selected: self.selected }, index);
        self.items.insert(at, item);
        self.drawn.clear();
        Some(())
    }

    /// `at` 番目の見出しを消す。無ければ `None`。
    pub(super) fn remove(&mut self, at: u32) -> Option<()> {
        let found = usize::try_from(at).ok().filter(|&found| found < self.items.len())?;
        let count = u32::try_from(self.items.len()).ok()?;
        self.items.remove(found);
        self.selected = selection_after_delete(Choice { count, selected: self.selected }, at);
        self.drawn.clear();
        Some(())
    }

    /// [`TCM_GETTOOLTIPS`] は覚えた値、[`TCM_SETTOOLTIPS`] は `value` を覚えて、前の値でなく 0 (guest/tooltip.golden)。TCM_GETIMAGELIST は
    /// 覚えた像の一覧で、受けていないタブは 0 (guest/sheeticon.golden の list none)。
    pub(super) const fn reference(&mut self, message: u32, value: u32) -> u32 {
        if message == TCM_GETIMAGELIST {
            return self.images;
        }
        if message == TCM_SETTOOLTIPS {
            self.tooltips = value;
            return 0;
        }
        self.tooltips
    }

    /// WM_SETFONT のフォントを覚える。
    pub(super) fn restyle(&mut self, font: u32) {
        self.font = font;
        self.drawn.clear();
    }

    /// 見出しを長方形 `items` に描いた。
    pub(super) fn drawn(&mut self, items: &[[i32; 4]]) {
        self.drawn = items.to_vec();
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, Tab};

    /// 画面の木が読む見出しは、並びの順の文字と、選んだ一つと、描いた長方形。足せば描いた長方形は忘れる。
    #[test]
    fn headings_name_the_selected_one() {
        let item = |text: &[u8]| Item { text: text.to_vec(), image: 0, param: 0 };
        let mut tab = Tab { items: vec![item(b"General"), item(b"&Sound")], selected: 1, ..Tab::default() };
        let read = |tab: &Tab| tab.headings().map(|heading| (heading.text.to_vec(), heading.selected, heading.at)).collect::<Vec<_>>();
        assert_eq!(read(&tab), [(b"General".to_vec(), false, None), (b"&Sound".to_vec(), true, None)]);
        tab.drawn(&[[2, 2, 50, 20], [50, 2, 98, 20]]);
        assert_eq!(read(&tab).iter().map(|heading| heading.2).collect::<Vec<_>>(), [Some([2, 2, 50, 20]), Some([50, 2, 98, 20])]);
        assert!(tab.insert(2, item(b"More")).is_some());
        assert!(read(&tab).iter().all(|heading| heading.2.is_none()));
    }
}
