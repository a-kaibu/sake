//! CheckMenuRadioItem の範囲の項目と、丸の印。
//!
//! Windows 実機 (guest/menuradio.golden) で測った規則: 範囲の項目 (区切りを除く) のうち選んだ一つに丸の印の種類 (MFT_RADIOCHECK) と
//! 印 (MFS_CHECKED) を付け、他は印だけを外す (種類は残る)。番号の範囲は、在る番号のうち最も小さい項目を持つメニューの中だけ。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};

use super::item::{ItemState, Kind, MFS_CHECKED, MFT_SEPARATOR, Mask};
use super::{At, Menus};

/// 範囲。
#[derive(Clone, Copy, Debug)]
pub struct Range {
    /// 初めの番号か位置。
    pub first: u32,
    /// 終わりの番号か位置。
    pub last: u32,
    /// 位置の範囲か。
    pub by_position: bool,
}

/// 範囲の項目一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// 番号か位置。
    pub key: u32,
    /// 持つメニュー。
    pub owner: u32,
    /// その中の位置。
    pub index: usize,
}

/// 範囲の項目 (区切りを除く) の、丸の印を付け直した後の種類と状態。`chosen` は選んだ項目か。
///
/// # 契約
/// - 後: 選んだ項目は種類に MFT_RADIOCHECK、状態に MFS_CHECKED が付く。他は状態の MFS_CHECKED だけが外れる @kani(menu_radio_marks) @test(sake::guests menuradio::the_default_host_matches_windows)
#[must_use]
pub const fn marked(kind: Kind, state: ItemState, chosen: bool) -> (Kind, ItemState) {
    if chosen { (kind.with_radio(), state.replaced(Mask(MFS_CHECKED), MFS_CHECKED)) } else { (kind, state.replaced(Mask(MFS_CHECKED), 0)) }
}

impl Menus {
    /// 丸の印を付けられる (在る、区切りでない) 項目か。
    fn markable(&self, menu: u32, index: usize) -> bool {
        self.item(menu, index).is_some_and(|item| !item.kind.has(MFT_SEPARATOR))
    }

    /// メニュー `menu` の、範囲 `range` の区切りでない項目。
    ///
    /// # 契約
    /// - 後: 位置の範囲なら `menu` の在る位置のもの。番号の範囲なら在る番号を小さい順に [`Menus::find_command`] で探し、最も小さい番号の項目と同じメニューのもの @test(radio_ranges_stay_in_the_menu_of_the_lowest_id) @test(sake::guests menuradio::the_default_host_matches_windows)
    #[must_use]
    pub fn radio_items(&self, menu: u32, range: Range) -> Vec<Member> {
        let Range { first, last, by_position } = range;
        let mut found: Vec<Member> = Vec::new();
        if by_position {
            let count = self.get(menu).map(|menu| menu.items.len()).absent(Absent::NotFound, 0);
            for (key, index) in (0u32..).zip(0..count) {
                if (first..=last).contains(&key) && self.markable(menu, index) {
                    found.push(Member { key, owner: menu, index });
                }
            }
            return found;
        }
        for key in self.ids(menu).into_iter().filter(|id| (first..=last).contains(id)) {
            let at = self.locate(menu, At { item: key, by_position: false });
            if let Some((owner, index)) = at.filter(|&(owner, index)| self.markable(owner, index))
                && found.first().is_none_or(|member| member.owner == owner)
            {
                found.push(Member { key, owner, index });
            }
        }
        found
    }
}
