//! メニュー全体の欄 (MENUINFO) と、既定の項目。

#[cfg(kani)]
mod proofs;

use sake_save::Save;

use super::item::{Item, ItemState, MFS_DEFAULT, MFS_DISABLED, MFS_GRAYED, MFT_SEPARATOR, Mask};
use super::{Menus, NotMenu};

/// 項目が無いか、外すことを表す番号。
pub const NO_ITEM: u32 = u32::MAX;
/// GMDI_USEDISABLED。
pub const GMDI_USEDISABLED: u32 = 1;
/// GMDI_GOINTOPOPUPS。
pub const GMDI_GOINTOPOPUPS: u32 = 2;
/// MENUINFO の大きさ。
pub const MENUINFO_LEN: u32 = 28;
/// MIM_MAXHEIGHT。
pub const MIM_MAXHEIGHT: u32 = 0x01;
/// MIM_BACKGROUND。
pub const MIM_BACKGROUND: u32 = 0x02;
/// MIM_HELPID。
pub const MIM_HELPID: u32 = 0x04;
/// MIM_MENUDATA。
pub const MIM_MENUDATA: u32 = 0x08;
/// MIM_STYLE。
pub const MIM_STYLE: u32 = 0x10;
/// MIM_APPLYTOSUBMENUS。
pub const MIM_APPLYTOSUBMENUS: u32 = 0x8000_0000;
/// 知っている欄の旗。
pub const MIM_ALL: u32 = MIM_MAXHEIGHT | MIM_BACKGROUND | MIM_HELPID | MIM_MENUDATA | MIM_STYLE | MIM_APPLYTOSUBMENUS;
/// 知っている様式 (MNS_NOCHECK・MNS_MODELESS・MNS_DRAGDROP・MNS_AUTODISMISS・MNS_NOTIFYBYPOS・MNS_CHECKORBMP)。
pub const MNS_ALL: u32 = 0xFC00_0000;

/// メニュー全体の欄 (MENUINFO の cbSize と fMask の後の 5 語)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Whole {
    /// 様式 (MNS_*)。
    pub style: u32,
    /// 高さの上限 (0 は画面の高さ)。
    pub max_height: u32,
    /// 背景のブラシ (0 は既定の色)。
    pub background: u32,
    /// ヘルプの番号。
    pub help: u32,
    /// アプリケーションのデータ。
    pub data: u32,
}

impl Whole {
    /// `mask` (MIM_*) の欄を `from` のものに替えた欄。
    ///
    /// # 契約
    /// - 後: `mask` の旗のある欄は `from` のもの、他は前のまま @kani(user_menu_whole_fields)
    #[must_use]
    pub const fn replaced(self, from: Whole, mask: u32) -> Whole {
        Whole {
            style: if mask & MIM_STYLE != 0 { from.style } else { self.style },
            max_height: if mask & MIM_MAXHEIGHT != 0 { from.max_height } else { self.max_height },
            background: if mask & MIM_BACKGROUND != 0 { from.background } else { self.background },
            help: if mask & MIM_HELPID != 0 { from.help } else { self.help },
            data: if mask & MIM_MENUDATA != 0 { from.data } else { self.data },
        }
    }

    /// MENUINFO の並びの 5 語から作る。
    ///
    /// # 契約
    /// - 後: dwStyle・cyMax・hbrBack・dwContextHelpID・dwMenuData の順の欄 @kani(user_menu_whole_fields)
    #[must_use]
    pub const fn of(words: [u32; 5]) -> Whole {
        let [style, max_height, background, help, data] = words;
        Whole { style, max_height, background, help, data }
    }

    /// MENUINFO の並びの 5 語。
    ///
    /// # 契約
    /// - 後: [`Self::of`] へ渡した語 @kani(user_menu_whole_fields)
    #[must_use]
    pub const fn words(self) -> [u32; 5] {
        [self.style, self.max_height, self.background, self.help, self.data]
    }

    /// 並べ方か描き方を変える欄が、どれも初めの値か。
    ///
    /// # 契約
    /// - 後: 様式・高さの上限・背景がどれも 0 なら真 (番号とデータは見ない) @kani(user_menu_whole_fields)
    #[must_use]
    pub const fn plain(self) -> bool {
        self.style == 0 && self.max_height == 0 && self.background == 0
    }
}

/// MENUINFO を書き読みする呼び出しの頭。
#[derive(Clone, Copy, Debug)]
pub struct Header {
    /// cbSize。
    pub size: u32,
    /// fMask。
    pub mask: Mim,
    /// 書く様式 (読むだけなら 0)。
    pub style: u32,
}

/// MENUINFO の欄の旗 (MIM_*)。
#[derive(Clone, Copy, Debug)]
pub struct Mim(pub u32);

/// GetMenuDefaultItem の旗 (GMDI_*)。
#[derive(Clone, Copy, Debug)]
pub struct Gmdi(pub u32);

/// SetMenuDefaultItem の指す項目。
#[derive(Clone, Copy, Debug)]
pub struct Chosen {
    /// 番号か位置 (-1 は外す)。
    pub item: u32,
    /// 位置で指すか。
    pub by_position: bool,
}

/// MENUINFO の頭の 2 語 (cbSize・fMask) と、書く様式 `style` が正しいか。
///
/// # 契約
/// - 後: cbSize が 28 で、知らない旗が無く、様式を書くなら知らない様式のビットも無ければ真 @kani(user_menu_whole_header)
#[must_use]
pub const fn sound(header: Header) -> bool {
    let Header { size, mask: Mim(mask), style } = header;
    size == MENUINFO_LEN && mask & !MIM_ALL == 0 && (mask & MIM_STYLE == 0 || style & !MNS_ALL == 0)
}

/// GetMenuDefaultItem が、状態 `state` の既定の項目を答えるか。
///
/// # 契約
/// - 後: 灰色でも選べなくもないか、GMDI_USEDISABLED があれば真 @kani(user_menu_default_usable)
const fn usable(state: u32, flags: u32) -> bool {
    state & (MFS_GRAYED | MFS_DISABLED) == 0 || flags & GMDI_USEDISABLED != 0
}

impl Menus {
    /// メニュー `handle` の既定の項目のうち、`flags` (GMDI_*) で答えるもの。
    ///
    /// # 契約
    /// - 拒む: `flags` で答える既定の項目が無ければ `None`
    /// - 後: 既定の印のある項目のうち `flags` で答える最初のもの (灰色の既定は飛ばして次の既定を見る。guest/menurandom.golden)。GMDI_GOINTOPOPUPS なら、サブメニューの中 (入れ子も) に答えるものがあればそれ @test(sake::guests menudefault::the_default_host_matches_windows) @test(sake::guests menurandom::the_default_host_matches_windows)
    #[must_use]
    pub fn default_item(&self, handle: u32, Gmdi(flags): Gmdi) -> Option<(u32, &Item)> {
        // サブメニューは輪にならない (Menus::holds_itself) ので、下りる繰り返しは終わる。
        let mut best = None;
        let mut at = Some(handle);
        while let Some(menu) = at.and_then(|at| self.get(at)) {
            let Some((index, item)) = (0u32..).zip(&menu.items).find(|(_, item)| item.state.has(MFS_DEFAULT) && usable(item.state.bits(), flags)) else { break };
            best = Some((index, item));
            at = item.sub.filter(|_| flags & GMDI_GOINTOPOPUPS != 0);
        }
        best
    }

    /// メニュー `handle` の既定の項目を、番号か位置 (`by_position`) の `item` にする (-1 は外す)。
    ///
    /// # 契約
    /// - 拒む: メニューでないハンドルは `NotMenu`
    /// - 後: 区切りでない項目があれば、それだけを既定にして真。-1 なら既定を外して真。他は何も変えずに偽 @test(sake::guests menudefault::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Chosen) -> Result<bool, NotMenu>)]
    pub fn set_default_item(&mut self, handle: u32, Chosen { item, by_position }: Chosen) -> Result<bool, NotMenu> {
        let menu = self.get_mut(handle).ok_or(NotMenu)?;
        let chosen = if by_position {
            Some(sake_num::host_len(item)).filter(|index| *index < menu.items.len())
        } else {
            menu.items.iter().position(|entry| entry.id == item)
        };
        let chosen = chosen.filter(|index| menu.items.get(*index).is_some_and(|entry| !entry.kind.has(MFT_SEPARATOR)));
        let chosen = if item == NO_ITEM { None } else { chosen };
        if chosen.is_none() && item != NO_ITEM {
            return Ok(false);
        }
        for (index, entry) in menu.items.iter_mut().enumerate() {
            entry.state = entry.state.replaced(Mask(MFS_DEFAULT), if chosen == Some(index) { MFS_DEFAULT } else { 0 });
        }
        Ok(true)
    }

    /// MIIM_STATE でメニュー `handle` の位置 `index` の項目に `state` を書くときの、書く状態と、書いた後で呼び出しが失敗するか。
    ///
    /// # 契約
    /// - 後: 項目の既定の印は `state` に無くても残る。`state` が既定の印を持ち、書く前のメニューに既定の項目 (書き先も) があれば、書いた上で
    ///   失敗 (真) @test(sake::guests menurandom::the_default_host_matches_windows)
    #[must_use]
    pub fn state_written(&self, handle: u32, index: usize, state: ItemState) -> (ItemState, bool) {
        let Some(menu) = self.get(handle) else { return (state, false) };
        let items = &menu.items;
        let held = items.get(index).is_some_and(|item| item.state.has(MFS_DEFAULT));
        let again = state.has(MFS_DEFAULT) && items.iter().any(|item| item.state.has(MFS_DEFAULT));
        (if held { state.replaced(Mask(MFS_DEFAULT), MFS_DEFAULT) } else { state }, again)
    }

    /// メニュー `handle` (`deep` ならサブメニューも入れ子まで) の、`mask` の欄を `from` のものに替える。
    ///
    /// # 契約
    /// - 後: それぞれのメニューの欄は [`Whole::replaced`]。メニューでないハンドルは何もしない @test(sake::guests menudefault::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Whole, Mim))]
    pub fn set_whole(&mut self, handle: u32, from: Whole, Mim(mask): Mim) {
        let mut pending = vec![handle];
        while let Some(at) = pending.pop() {
            let Some(menu) = self.get_mut(at) else { continue };
            menu.whole = menu.whole.replaced(from, mask);
            if mask & MIM_APPLYTOSUBMENUS != 0 {
                pending.extend(menu.items.iter().filter_map(|item| item.sub));
            }
        }
    }
}
