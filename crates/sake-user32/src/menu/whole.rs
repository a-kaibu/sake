//! メニューの既定の項目と、メニュー全体の欄 (SetMenuDefaultItem・GetMenuDefaultItem・GetMenuInfo・SetMenuInfo)。
//!
//! Windows 実機 (guest/menudefault.golden) で測った規則:
//! - 既定の項目は状態 MFS_DEFAULT の項目。SetMenuDefaultItem は、そのメニューの項目だけを番号か位置で探し (サブメニューの中は探さない)、他の
//!   項目の既定を外して付ける。-1 は外すだけで TRUE。区切りと無い項目は、何も変えずに FALSE (最後のエラーも変えない)。
//! - GetMenuDefaultItem は、既定の項目が灰色なら GMDI_USEDISABLED が無ければ -1。GMDI_GOINTOPOPUPS があってサブメニューの項目なら、その中の
//!   既定の項目を答え、中に無ければサブメニューの項目そのものを答える。無ければ -1 で、最後のエラーは変えない。
//! - GetMenuInfo は、頼まれた欄だけを書く。MIM_APPLYTOSUBMENUS は SetMenuInfo だけが使い、サブメニューへ入れ子まで及ぶ。cbSize が 28 で
//!   ない、知らない欄の旗、NULL の構造体、dwStyle の知らないビットは ERROR_INVALID_PARAMETER。
//! - メニューでないハンドルは ERROR_INVALID_MENU_HANDLE。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, Flags, Hmenu, MenuItem};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use crate::menu::item::{Item, ItemState, MFS_DEFAULT, MFS_DISABLED, MFS_GRAYED, MFT_SEPARATOR};
use crate::menu::{Menus, NotMenu, is_bar};
use sake::win::{Reply, access_violation};

#[cfg(kani)]
mod proofs;

/// 関数の表。
pub static APIS: [Api; 4] = [
    row!(User32, "SetMenuDefaultItem", set_menu_default_item),
    row!(User32, "GetMenuDefaultItem", get_menu_default_item),
    row!(User32, "GetMenuInfo", get_menu_info),
    row!(User32, "SetMenuInfo", set_menu_info),
];

/// 項目が無いか、外すことを表す番号。
const NO_ITEM: u32 = u32::MAX;
/// GMDI_USEDISABLED。
const GMDI_USEDISABLED: u32 = 1;
/// GMDI_GOINTOPOPUPS。
const GMDI_GOINTOPOPUPS: u32 = 2;
/// MENUINFO の大きさ。
const MENUINFO_LEN: u32 = 28;
/// MIM_MAXHEIGHT。
const MIM_MAXHEIGHT: u32 = 0x01;
/// MIM_BACKGROUND。
const MIM_BACKGROUND: u32 = 0x02;
/// MIM_HELPID。
const MIM_HELPID: u32 = 0x04;
/// MIM_MENUDATA。
const MIM_MENUDATA: u32 = 0x08;
/// MIM_STYLE。
const MIM_STYLE: u32 = 0x10;
/// MIM_APPLYTOSUBMENUS。
const MIM_APPLYTOSUBMENUS: u32 = 0x8000_0000;
/// 知っている欄の旗。
const MIM_ALL: u32 = MIM_MAXHEIGHT | MIM_BACKGROUND | MIM_HELPID | MIM_MENUDATA | MIM_STYLE | MIM_APPLYTOSUBMENUS;
/// 知っている様式 (MNS_NOCHECK・MNS_MODELESS・MNS_DRAGDROP・MNS_AUTODISMISS・MNS_NOTIFYBYPOS・MNS_CHECKORBMP)。
const MNS_ALL: u32 = 0xFC00_0000;

/// メニュー全体の欄 (MENUINFO の cbSize と fMask の後の 5 語)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Whole {
    /// 様式 (MNS_*)。
    #[save(1)]
    pub style: u32,
    /// 高さの上限 (0 は画面の高さ)。
    #[save(2)]
    pub max_height: u32,
    /// 背景のブラシ (0 は既定の色)。
    #[save(3)]
    pub background: u32,
    /// ヘルプの番号。
    #[save(4)]
    pub help: u32,
    /// アプリケーションのデータ。
    #[save(5)]
    pub data: u32,
}

impl Whole {
    /// `mask` (MIM_*) の欄を `from` のものに替えた欄。
    ///
    /// # 契約
    /// - 後: `mask` の旗のある欄は `from` のもの、他は前のまま @kani(user_menu_whole_fields)
    ///
    /// 篩型で絞らない: 欄と旗はどの値でも (写すだけ)
    const fn replaced(self, from: Whole, mask: u32) -> Whole {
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
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    const fn of(words: [u32; 5]) -> Whole {
        let [style, max_height, background, help, data] = words;
        Whole { style, max_height, background, help, data }
    }

    /// MENUINFO の並びの 5 語。
    ///
    /// # 契約
    /// - 後: [`Self::of`] へ渡した語 @kani(user_menu_whole_fields)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    const fn words(self) -> [u32; 5] {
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

/// MENUINFO の頭の 2 語 (cbSize・fMask) と、書く様式 `style` が正しいか。
///
/// # 契約
/// - 後: cbSize が 28 で、知らない旗が無く、様式を書くなら知らない様式のビットも無ければ真 @kani(user_menu_whole_header)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
const fn sound(size: u32, mask: u32, style: u32) -> bool {
    size == MENUINFO_LEN && mask & !MIM_ALL == 0 && (mask & MIM_STYLE == 0 || style & !MNS_ALL == 0)
}

/// GetMenuDefaultItem が、状態 `state` の既定の項目を答えるか。
///
/// # 契約
/// - 後: 灰色でも選べなくもないか、GMDI_USEDISABLED があれば真 @kani(user_menu_default_usable)
///
/// 篩型で絞らない: 状態と旗はどの値でも (ビットを見るだけ)
const fn usable(state: u32, flags: u32) -> bool {
    state & (MFS_GRAYED | MFS_DISABLED) == 0 || flags & GMDI_USEDISABLED != 0
}

impl Menus {
    /// メニュー `handle` の既定の項目のうち、`flags` (GMDI_*) で答えるもの。
    ///
    /// # 契約
    /// - 拒む: `flags` で答える既定の項目が無ければ `None`
    /// - 後: 既定の印のある項目のうち `flags` で答える最初のもの (灰色の既定は飛ばして次の既定を見る。guest/menurandom.golden)。GMDI_GOINTOPOPUPS なら、サブメニューの中 (入れ子も) に答えるものがあればそれ @test(sake::guests menudefault::the_default_host_matches_windows) @test(sake::guests menurandom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルと旗はどの値でも (表を引くだけ)
    fn default_item(&self, handle: u32, flags: u32) -> Option<(u32, &Item)> {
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
    /// - 変える: self.menus
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (探すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, bool) -> Result<bool, NotMenu>)]
    fn set_default_item(&mut self, handle: u32, item: u32, by_position: bool) -> Result<bool, NotMenu> {
        let menu = self.get_mut(handle).ok_or(NotMenu)?;
        let chosen = if by_position {
            Some(sake::guest::host_len(item)).filter(|index| *index < menu.items.len())
        } else {
            menu.items.iter().position(|entry| entry.id == item)
        };
        let chosen = chosen.filter(|index| menu.items.get(*index).is_some_and(|entry| !entry.kind.has(MFT_SEPARATOR)));
        let chosen = if item == NO_ITEM { None } else { chosen };
        if chosen.is_none() && item != NO_ITEM {
            return Ok(false);
        }
        for (index, entry) in menu.items.iter_mut().enumerate() {
            entry.state = entry.state.replaced(MFS_DEFAULT, if chosen == Some(index) { MFS_DEFAULT } else { 0 });
        }
        Ok(true)
    }

    /// MIIM_STATE でメニュー `handle` の位置 `index` の項目に `state` を書くときの、書く状態と、書いた後で呼び出しが失敗するか。
    ///
    /// # 契約
    /// - 後: 項目の既定の印は `state` に無くても残る。`state` が既定の印を持ち、書く前のメニューに既定の項目 (書き先も) があれば、書いた上で
    ///   失敗 (真) @test(sake::guests menurandom::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (表を引くだけ)
    pub(super) fn state_written(&self, handle: u32, index: usize, state: ItemState) -> (ItemState, bool) {
        let Some(menu) = self.get(handle) else { return (state, false) };
        let items = &menu.items;
        let held = items.get(index).is_some_and(|item| item.state.has(MFS_DEFAULT));
        let again = state.has(MFS_DEFAULT) && items.iter().any(|item| item.state.has(MFS_DEFAULT));
        (if held { state.replaced(MFS_DEFAULT, MFS_DEFAULT) } else { state }, again)
    }

    /// メニュー `handle` (`deep` ならサブメニューも入れ子まで) の、`mask` の欄を `from` のものに替える。
    ///
    /// # 契約
    /// - 後: それぞれのメニューの欄は [`Whole::replaced`]。メニューでないハンドルは何もしない @test(sake::guests menudefault::the_default_host_matches_windows)
    /// - 変える: self.menus
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Whole, u32))]
    fn set_whole(&mut self, handle: u32, from: Whole, mask: u32) {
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

/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目、kome の失敗なら `End`
/// - 後: [`Menus::set_default_item`] の答え。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menudefault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32)) -> Result<Reply, End>)]
fn set_menu_default_item(ctx: &mut Ctx<'_, '_, User>, (menu, item, by_position): (Hmenu, MenuItem, Bool32)) -> Result<Reply, End> {
    if is_bar(ctx, menu.0) {
        return Err(unsupported("SetMenuDefaultItem", User32Case::MarkMenuBarItem));
    }
    match ctx.dll_mut().menus.set_default_item(menu.0, item.0, by_position.0 != 0) {
        Ok(done) => Ok(Reply::Return(u32::from(done))),
        Err(NotMenu) => ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 既定の項目の位置 (`by_position` が 0 なら番号)。無ければ -1。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menudefault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Bool32, Flags)) -> Result<Reply, End>)]
fn get_menu_default_item(ctx: &mut Ctx<'_, '_, User>, (menu, by_position, flags): (Hmenu, Bool32, Flags)) -> Result<Reply, End> {
    let menus = &ctx.dll().menus;
    if menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, NO_ITEM);
    }
    let answer = match menus.default_item(menu.0, flags.0) {
        None => NO_ITEM,
        Some((index, _)) if by_position.0 != 0 => index,
        Some((_, item)) => item.id,
    };
    Ok(Reply::Return(answer))
}

/// GetMenuInfo・SetMenuInfo に渡された、正しい MENUINFO。
#[derive(Clone, Copy)]
struct Asked {
    /// 頼まれた欄 (MIM_*)。
    mask: u32,
    /// 構造体の欄。
    given: Whole,
    /// メニューの今の欄。
    held: Whole,
}

/// ゲストの番地 `info` の MENUINFO を読み、メニュー `menu` と一緒に確かめる。様式の欄は、書く (`writes`) ときだけ確かめる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 正しければ構造体とメニューの欄。NULL の構造体と [`sound`] でない頭は ERROR_INVALID_PARAMETER、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE の答え。読めなければ access violation の答え @test(sake::guests menudefault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (読んで比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Va), bool) -> Result<Result<Asked, Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, User>, (menu, info): (Hmenu, Va), writes: bool) -> Result<Result<Asked, Reply>, End> {
    if info.get() == 0 {
        return Ok(Err(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?));
    }
    let eip = ctx.at().eip;
    let [size, mask, style, max_height, background, help, data] = match abi::read_value::<[u32; 7]>(ctx.core().process, ctx.env(), info).or_fault()? {
        Ok(words) => words,
        Err(fault) => return Ok(Err(Reply::Raise(access_violation(eip, fault)))),
    };
    if !sound(size, mask, if writes { style } else { 0 }) {
        return Ok(Err(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?));
    }
    let Some(held) = ctx.dll().menus.get(menu.0).map(|menu| menu.whole) else {
        return Ok(Err(ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE)?));
    };
    Ok(Ok(Asked { mask, given: Whole::of([style, max_height, background, help, data]), held }))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 頼まれた欄だけを書いて TRUE。受けない構造体とメニューは [`asked`] の答え。書けなければ access violation @test(sake::guests menudefault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Va)) -> Result<Reply, End>)]
fn get_menu_info(ctx: &mut Ctx<'_, '_, User>, (menu, info): (Hmenu, Va)) -> Result<Reply, End> {
    let Asked { mask, given, held } = match asked(ctx, (menu, info), false)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let mut bytes = [0u8; 28];
    let [style, max_height, background, help, data] = given.replaced(held, mask).words();
    for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([MENUINFO_LEN, mask, style, max_height, background, help, data]) {
        *slot = word.to_le_bytes();
    }
    let eip = ctx.at().eip;
    match abi::write_bytes(ctx.core().process, ctx.env(), info, &bytes).or_fault()? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(eip, fault))),
    }
}

/// # 契約
/// - 拒む: ウィンドウのメニューの行のメニュー、kome の失敗なら `End`
/// - 後: 頼まれた欄を替えて TRUE ([`Menus::set_whole`])。受けない構造体とメニューは、何も変えずに [`asked`] の答え @test(sake::guests menudefault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Va)) -> Result<Reply, End>)]
fn set_menu_info(ctx: &mut Ctx<'_, '_, User>, (menu, info): (Hmenu, Va)) -> Result<Reply, End> {
    let Asked { mask, given, held: _ } = match asked(ctx, (menu, info), true)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    if is_bar(ctx, menu.0) {
        return Err(unsupported("SetMenuInfo", User32Case::MenuBarLook));
    }
    ctx.dll_mut().menus.set_whole(menu.0, given, mask);
    Ok(Reply::Return(TRUE))
}
