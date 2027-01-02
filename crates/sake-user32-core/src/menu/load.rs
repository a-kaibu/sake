//! 雛形からメニューを作る関数: LoadMenuA・W (資源 RT_MENU) と LoadMenuIndirectA・W (メモリ)。雛形の読み方は [`super::template`]。
//!
//! 資源の名前は版の文字で読み、モジュールの資源を引くことだけを呼び出し元に尋ねる。在るメニューは新しいメニュー (サブメニューも新しく作る) の
//! ハンドルを返して最後のエラーを変えず、無いメニューは NULL と ERROR_RESOURCE_NAME_NOT_FOUND。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_core::end::Case;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Menus, template};
use crate::cases::User32Case;
use crate::tableask::{Found, TableResource, name_at};

#[cfg(test)]
mod tests;

/// メニューの資源の種類 (RT_MENU)。
const RT_MENU: u16 = 4;
/// メモリの雛形を読む最も大きいバイト数。
const TEMPLATE_LIMIT: usize = 0x1_0000;
/// ゲストのページの大きさ。
const PAGE: u32 = 0x1000;

/// 雛形からメニューを作る関数の借りる状態。
pub struct Loading<'a> {
    /// メニューの表。
    pub menus: &'a mut Menus,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `at` から続けて読めるバイト (多くても [`TEMPLATE_LIMIT`])。雛形の大きさは中身を読むまで分からないので、ページごとに読めるだけ読む。
///
/// # Errors
/// 読めないことの他の失敗。
///
/// # 契約
/// - 後: 読めない番地か限りまでのバイト @test(a_template_is_read_up_to_the_first_unreadable_page)
pub fn readable(guest: &mut Guest<'_>, at: u32) -> Result<Vec<u8>, Halt> {
    let mut bytes = Vec::new();
    let mut next = at;
    while bytes.len() < TEMPLATE_LIMIT {
        let left = PAGE.wrapping_sub(next % PAGE);
        let mut page = match guest.read_vec(Va::new(next), sake_num::host_len(left)) {
            Ok(page) => page,
            Err(Halt::Fault(_)) => break,
            Err(halt) => return Err(halt),
        };
        bytes.append(&mut page);
        let Some(after) = next.checked_add(left) else { break };
        next = after;
    }
    Ok(bytes)
}

/// 雛形を読んで作ったメニューの止まり方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `LoadMenuIndirectA`・`LoadMenuIndirectW`: メモリの雛形 `template` からメニューを作る。
///
/// # Errors
/// 壊れた雛形などの扱わない雛形。
///
/// # 契約
/// - 後: 新しいメニュー。知らない版なら NULL (最後のエラーは変えない) @test(sake::guests menuload::the_default_host_matches_windows) @test(sake::guests menuodd::the_default_host_matches_windows)
pub fn load_menu_indirect(mut view: Loading<'_>, (template,): (Va,)) -> Result<Answer, Halt> {
    let bytes = readable(&mut view.guest, template.get())?;
    let made = template::build(view.menus, template.get(), &bytes).map_err(refused)?;
    Ok(Answer::new(made.absent(Absent::NotFound, 0)))
}

/// `LoadMenuA`・`LoadMenuW`: 資源のメニューを読む。
pub struct LoadMenu<L>(PhantomData<L>);

impl<L: Letters> Operation for LoadMenu<L> {
    type Args = (Hinstance, Va);
    type State<'a> = Loading<'a>;
    type Ask = TableResource;
    type Next = ();

    fn start(mut view: Loading<'_>, (module, name): (Hinstance, Va)) -> Result<Step<TableResource, ()>, Halt> {
        let key = name_at::<L>(view.guest.reborrow(), name)?;
        Ok(Step::Ask(TableResource { kind: RT_MENU, module: module.0, key }, ()))
    }

    fn resume(view: Loading<'_>, (): (), reply: Option<Found>) -> Result<Step<TableResource, ()>, Halt> {
        let Some((base, bytes)) = reply else {
            return Ok(Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0)));
        };
        let made = template::build(view.menus, base, &bytes).map_err(refused)?;
        made.map(|menu| Step::Done(Answer::new(menu))).ok_or(refused(User32Case::UnknownMenuVersion))
    }
}
