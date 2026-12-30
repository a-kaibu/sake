//! USER のメニューの項目を足し、入れ、変える関数。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16_core::menu::Change;
use sake_win16_core::system::AfterFlat;

use super::user32;
use crate::gate::{Call16, Reply16};
use crate::guest;

/// 項目が別のメニューを開く (MF_POPUP)。
const MF_POPUP: u32 = 0x10;
/// 項目がビットマップ (MF_BITMAP)。
const MF_BITMAP: u32 = 0x4;
/// 項目が区切り (MF_SEPARATOR)。
const MF_SEPARATOR: u32 = 0x800;
/// 項目をプログラムが描く (MF_OWNERDRAW)。
const MF_OWNERDRAW: u32 = 0x100;

/// 項目の番号と中身を 32 ビットの値にする。番号は MF_POPUP ならメニューのハンドル。中身はビットマップならハンドル、区切りと
/// 自分で描く項目なら積んだ値、他は文字列の番地。
///
/// # 契約
/// - 拒む: 文字列の指す所が無ければ `End`
/// - 後: 番号と中身 @test(sake::win16gui menus_are_built_with_narrow_values)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32, u32, u32) -> Result<(u32, u32), End>)]
fn menu_item(ctx: &mut Ctx<'_, '_, Win16>, flags: u32, id: u32, item: u32) -> Result<(u32, u32), End> {
    let id = if flags & MF_POPUP == 0 { id } else { guest::wide(ctx, id)? };
    let item = if flags & MF_BITMAP != 0 {
        guest::wide(ctx, item)?
    } else if flags & (MF_SEPARATOR | MF_OWNERDRAW) != 0 {
        item
    } else {
        guest::far(ctx, item)?
    };
    Ok((id, item))
}

/// 末尾へ項目を足す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、文字列の指す所が無ければ `End`
/// - 後: AppendMenuA の答え @test(sake::win16gui menus_are_built_with_narrow_values)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn append_menu(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [menu, flags, id, item] = call.args[..] else { return Err(state("引数の数")) };
    let (id, item) = menu_item(ctx, flags, id, item)?;
    Ok(user32("AppendMenuA", &[guest::wide(ctx, menu)?, flags, id, item], AfterFlat::Plain))
}

/// 指す項目の所へ入れるか、指す項目を変える。
///
/// # 契約
/// - 拒む: 引数の数が違うか、文字列の指す所が無ければ `End`
/// - 後: `name` の答え @test(sake::win16gui menus_are_built_with_narrow_values)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16, &str) -> Result<Reply16, End>)]
pub(super) fn at_menu(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16, name: &'static str) -> Result<Reply16, End> {
    let [menu, at, flags, id, item] = call.args[..] else { return Err(state("引数の数")) };
    let (id, item) = menu_item(ctx, flags, id, item)?;
    Ok(user32(name, &[guest::wide(ctx, menu)?, at, flags, id, item], AfterFlat::Plain))
}

/// Windows 3.0 より前からの ChangeMenu。操作のビットで今の関数のどれかになる (Windows 3.1 SDK の文書。16 ビットだけの関数で
/// 実機未確認)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、文字列の指す所が無ければ `End`
/// - 後: MF_APPEND は AppendMenuA、MF_DELETE は DeleteMenu、MF_REMOVE は RemoveMenu、MF_CHANGE は ModifyMenuA、他は
///   InsertMenuA。操作のビットは除いて渡す @test(sake::win16gui menus_are_built_with_narrow_values)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn change_menu(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [menu, at, item, id, flags] = call.args[..] else { return Err(state("引数の数")) };
    let menu = guest::wide(ctx, menu)?;
    let (change, rest) = Change::of(flags);
    Ok(match change {
        Change::Delete => user32("DeleteMenu", &[menu, at, rest], AfterFlat::Plain),
        Change::Remove => user32("RemoveMenu", &[menu, at, rest], AfterFlat::Plain),
        Change::Append => {
            let (id, item) = menu_item(ctx, rest, id, item)?;
            user32("AppendMenuA", &[menu, rest, id, item], AfterFlat::Plain)
        }
        Change::Modify => {
            let (id, item) = menu_item(ctx, rest, id, item)?;
            user32("ModifyMenuA", &[menu, at, rest, id, item], AfterFlat::Plain)
        }
        Change::Insert => {
            let (id, item) = menu_item(ctx, rest, id, item)?;
            user32("InsertMenuA", &[menu, at, rest, id, item], AfterFlat::Plain)
        }
    })
}
