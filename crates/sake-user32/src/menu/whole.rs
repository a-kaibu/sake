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

use sake_user32_core::menu::whole::{Chosen, Gmdi, Header, MENUINFO_LEN, Mim, NO_ITEM, Whole, sound};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, Flags, Hmenu, MenuItem};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use crate::menu::{NotMenu, is_bar};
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


/// # 契約
/// - 拒む: ウィンドウのメニューの行の項目、kome の失敗なら `End`
/// - 後: [`Menus::set_default_item`] の答え。メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE @test(sake::guests menudefault::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, MenuItem, Bool32)) -> Result<Reply, End>)]
fn set_menu_default_item(ctx: &mut Ctx<'_, '_, User>, (menu, item, by_position): (Hmenu, MenuItem, Bool32)) -> Result<Reply, End> {
    if is_bar(ctx, menu.0) {
        return Err(unsupported("SetMenuDefaultItem", User32Case::MarkMenuBarItem));
    }
    match ctx.dll_mut().menus.set_default_item(menu.0, Chosen { item: item.0, by_position: by_position.0 != 0 }) {
        Ok(done) => Ok(Reply::Return(u32::from(done))),
        Err(NotMenu) => ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 既定の項目の位置 (`by_position` が 0 なら番号)。無ければ -1。メニューでなければ ERROR_INVALID_MENU_HANDLE で -1 @test(sake::guests menudefault::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Bool32, Flags)) -> Result<Reply, End>)]
fn get_menu_default_item(ctx: &mut Ctx<'_, '_, User>, (menu, by_position, flags): (Hmenu, Bool32, Flags)) -> Result<Reply, End> {
    let menus = &ctx.dll().menus;
    if menus.get(menu.0).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, NO_ITEM);
    }
    let answer = match menus.default_item(menu.0, Gmdi(flags.0)) {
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
    if !sound(Header { size, mask: Mim(mask), style: if writes { style } else { 0 } }) {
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmenu, Va)) -> Result<Reply, End>)]
fn set_menu_info(ctx: &mut Ctx<'_, '_, User>, (menu, info): (Hmenu, Va)) -> Result<Reply, End> {
    let Asked { mask, given, held: _ } = match asked(ctx, (menu, info), true)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    if is_bar(ctx, menu.0) {
        return Err(unsupported("SetMenuInfo", User32Case::MenuBarLook));
    }
    ctx.dll_mut().menus.set_whole(menu.0, given, Mim(mask));
    Ok(Reply::Return(TRUE))
}
