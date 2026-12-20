//! メニューを作る CreateMenu と CreatePopupMenu (NScripter の体験版がポップアップのメニューを作って項目を足すもの)。
//!
//! Windows 実機 (guest/insertmenu.golden) で測った規則:
//! - どちらも空のメニューのハンドルを返し、最後のエラーは変えない。中身に違いは無い。

use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::menu::Menu;
use crate::end::End;
use crate::win::api::{Api, api};
use crate::win::Reply;

/// メニューを作る関数。
pub static APIS: [Api; 2] = [
    api!(User32, "CreateMenu", create_menu),
    api!(User32, "CreatePopupMenu", create_popup_menu),
];

/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 空のメニューのハンドル。最後のエラーは変えない @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn create_menu(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let handle = ctx.dll_mut().menus.insert(Menu::default()).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`
/// - 後: 空のメニューのハンドル (中身は CreateMenu と同じく空のメニュー)。最後のエラーは変えない @test(sake::guests insertmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn create_popup_menu(ctx: &mut Ctx<'_, '_, User>, args: ()) -> Result<Reply, End> {
    create_menu(ctx, args)
}
