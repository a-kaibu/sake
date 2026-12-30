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

#[cfg(test)]
mod tests;

use sake_winapi::args::Hmenu;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Editing, refused};
use crate::cases::User32Case;
use crate::menu::whole::{Header, MENUINFO_LEN, Mim, Whole, sound};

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
/// - 拒む: 拒む
/// - 後: 正しければ構造体とメニューの欄。NULL の構造体と [`sound`] でない頭は ERROR_INVALID_PARAMETER、メニューでなければ ERROR_INVALID_MENU_HANDLE で FALSE の答え。読めなければ access violation の答え @test(sake::guests menudefault::the_default_host_matches_windows)
fn asked(view: &mut Editing<'_>, (menu, info): (Hmenu, Va), writes: bool) -> Result<Result<Asked, Answer>, Halt> {
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, FALSE);
    if info.get() == 0 {
        return Ok(Err(invalid));
    }
    let [size, mask, style, max_height, background, help, data] = view.guest.words::<7>(info)?;
    if !sound(Header { size, mask: Mim(mask), style: if writes { style } else { 0 } }) {
        return Ok(Err(invalid));
    }
    let Some(held) = view.menus.get(menu.0).map(|menu| menu.whole) else {
        return Ok(Err(Answer::fail(WinError::INVALID_MENU_HANDLE, FALSE)));
    };
    Ok(Ok(Asked { mask, given: Whole::of([style, max_height, background, help, data]), held }))
}

/// `GetMenuInfo`。
///
/// # Errors
///
/// 読み書きできない番地は access violation。
///
/// # 契約
/// - 拒む: 拒む
/// - 後: 頼まれた欄だけを書いて TRUE。受けない構造体とメニューは [`asked`] の答え。書けなければ access violation @test(menu_info_round_trips) @test(sake::guests menudefault::the_default_host_matches_windows)
pub fn get_menu_info(mut view: Editing<'_>, (menu, info): (Hmenu, Va)) -> Result<Answer, Halt> {
    let Asked { mask, given, held } = match asked(&mut view, (menu, info), false)? {
        Ok(asked) => asked,
        Err(answer) => return Ok(answer),
    };
    let [style, max_height, background, help, data] = given.replaced(held, mask).words();
    let bytes: Vec<u8> = [MENUINFO_LEN, mask, style, max_height, background, help, data].iter().flat_map(|word| word.to_le_bytes()).collect();
    view.guest.write(info, &bytes)?;
    Ok(Answer::new(TRUE))
}

/// `SetMenuInfo`。
///
/// # Errors
///
/// 読み書きできない番地は access violation。
///
/// # 契約
/// - 拒む: ウィンドウのメニューの行のメニュー、拒む
/// - 後: 頼まれた欄を替えて TRUE ([`crate::menu::Menus::set_whole`])。受けない構造体とメニューは、何も変えずに [`asked`] の答え @test(menu_info_round_trips) @test(sake::guests menudefault::the_default_host_matches_windows)
pub fn set_menu_info(mut view: Editing<'_>, (menu, info): (Hmenu, Va)) -> Result<Answer, Halt> {
    let Asked { mask, given, held: _ } = match asked(&mut view, (menu, info), true)? {
        Ok(asked) => asked,
        Err(answer) => return Ok(answer),
    };
    if view.bars.holds(menu.0) {
        return Err(refused(User32Case::MenuBarLook));
    }
    view.menus.set_whole(menu.0, given, Mim(mask));
    Ok(Answer::new(TRUE))
}
