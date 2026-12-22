//! ComboBox の一覧 (CB_*) と、中の Edit。
//!
//! Windows 実機 (guest/dxmenu.golden の combo): CBS_SORT の一覧は CB_ADDSTRING の文字を並びの順の所に入れてその位置を返す。
//! CB_SETCURSEL は項目を選んで中の Edit へその文字の WM_SETTEXT を送り、選んだ位置を返す。番号が -1 なら選びを解いて空の文字を、
//! 他の一覧の外の番号なら選びを変えずに今の選びの文字を送って、-1 を返す (guest/dlgfocus.golden)。
//! CB_GETLBTEXT・CB_GETLBTEXTLEN は終わりの NUL を除いた長さで、番号が一覧の外なら -1 (受け取る場所を変えない)。
//! CB_GETLBTEXT・CB_GETLBTEXTLEN の一覧の外の番号は最後のエラーを ERROR_INVALID_INDEX にし、CBS_SORT の CB_ADDSTRING と選べた CB_SETCURSEL は 0 にする。

use core::cmp::Ordering;

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};

use super::super::{Hwnd, Role};
use super::{Control, Kind, TEXT_LIMIT, WM_SETTEXT};
use super::super::seq::{self, Check, Done, Param, Send, Step};

/// CB_ADDSTRING。
pub(in crate::win::user32) const CB_ADDSTRING: u32 = 0x0143;
/// CB_GETCOUNT。
pub(in crate::win::user32) const CB_GETCOUNT: u32 = 0x0146;
/// CB_GETCURSEL。
pub(in crate::win::user32) const CB_GETCURSEL: u32 = 0x0147;
/// CB_GETLBTEXT。
pub(super) const CB_GETLBTEXT: u32 = 0x0148;
/// CB_GETLBTEXTLEN。
pub(super) const CB_GETLBTEXTLEN: u32 = 0x0149;
/// CB_SETCURSEL。
pub(in crate::win::user32) const CB_SETCURSEL: u32 = 0x014E;
/// CB_ERR。
const CB_ERR: u32 = u32::MAX;

/// コンボボックスの一覧。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    /// 項目 (一覧の順)。
    items: Vec<Vec<u8>>,
    /// 並びの順に入れるか (CBS_SORT)。
    sorted: bool,
    /// 選んだ項目の位置。
    selected: Option<usize>,
}

impl List {
    /// 空の一覧。
    ///
    /// # 契約
    /// - 後: 項目も選びも無い一覧 @test(a_sorted_list_inserts_in_order)
    #[must_use]
    pub const fn new(sorted: bool) -> List {
        List { items: Vec::new(), sorted, selected: None }
    }

    /// 項目の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 項目の数 @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (収まらなければ断る)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    pub fn count(&self) -> Option<u32> {
        u32::try_from(self.items.len()).ok()
    }

    /// 文字 `text` を入れ、その位置を返す。`order` は並びの順。
    ///
    /// # 契約
    /// - 拒む: 並びの順を決められないか、同じ順で綴りの違う項目があれば `ComboUnsortedText`、選んだ項目があるときに前へ入れるなら `ComboInsertBeforeSelection`
    ///   (どちらも Windows で測っていない)
    /// - 後: 並べる一覧なら、`text` 以下の項目の後、他は終わりに入れた位置 @test(a_sorted_list_inserts_in_order) @test(sake::guests dxmenu::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(a_sorted_list_inserts_in_order)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (比べて写すだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Vec<u8>, F) -> Result<usize, User32Case>)]
    pub fn add<F: Fn(&[u8], &[u8]) -> Option<Ordering>>(&mut self, text: Vec<u8>, order: F) -> Result<usize, User32Case> {
        let mut place = self.items.len();
        if self.sorted {
            place = 0;
            for item in &self.items {
                match order(item, &text).ok_or(User32Case::ComboUnsortedText)? {
                    Ordering::Less => place = place.saturating_add(1),
                    Ordering::Equal if *item == text => place = place.saturating_add(1),
                    Ordering::Equal => return Err(User32Case::ComboUnsortedText),
                    Ordering::Greater => {}
                }
            }
        }
        if self.selected.is_some_and(|selected| place <= selected) {
            return Err(User32Case::ComboInsertBeforeSelection);
        }
        self.items.insert(place, text);
        Ok(place)
    }

    /// 番号 `index` (メッセージの wParam) の項目の位置。
    ///
    /// # 契約
    /// - 拒む: 一覧の外の番号 (-1 も) なら `None`
    /// - 後: 項目の位置 @test(a_sorted_list_inserts_in_order)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外なら断る)
    #[flux_rs::spec(fn(&Self, u32) -> Option<usize>)]
    fn place(&self, index: u32) -> Option<usize> {
        usize::try_from(index).ok().filter(|index| *index < self.items.len())
    }

    /// 番号 `index` の項目の文字。
    ///
    /// # 契約
    /// - 拒む: 一覧の外の番号なら `None`
    /// - 後: 項目の文字 @test(sake::guests dxmenu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外なら断る)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<&[u8]>)]
    pub fn item(&self, index: u32) -> Option<&[u8]> {
        self.items.get(self.place(index)?).map(Vec::as_slice)
    }

    /// 番号 `index` の項目を選ぶ。-1 は選びを解き、他の一覧の外の番号は選びを変えない。
    ///
    /// # 契約
    /// - 拒む: 一覧の外の番号なら偽
    /// - 後: 項目を選んで真、-1 なら選びを解いて偽 @test(sake::guests dxmenu::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (外なら選ばない)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub fn select(&mut self, index: u32) -> bool {
        let place = self.place(index);
        if place.is_some() || index == CB_ERR {
            self.selected = place;
        }
        place.is_some()
    }

    /// 選んだ項目の番号。
    ///
    /// # 契約
    /// - 拒む: 選んでいなければ `None`
    /// - 後: 選んだ項目の番号 @test(sake::guests dxmenu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号は一覧の中 (数が 32 ビットに収まらなければ断る)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    pub fn selected(&self) -> Option<u32> {
        self.selected.and_then(|index| u32::try_from(index).ok())
    }
}

/// コンボボックス `hwnd` の一覧。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反
/// - 後: その一覧
/// - 変える: user.windows
/// - 失敗: 何も変えない
fn list(user: &mut User, hwnd: Hwnd) -> Result<&mut List, End> {
    match user.windows.get_mut(&hwnd).map(|window| &mut window.role) {
        Some(Role::Control(Control { kind: Kind::ComboBox { list, .. }, .. })) => Ok(list),
        Some(Role::Guest | Role::Screen | Role::Dialog(_) | Role::Control(_)) | None => Err(state("一覧を持つコンボボックスが無い")),
    }
}

/// コンボボックス `hwnd` の選んだ項目の文字と終わりの NUL。選んでいなければ空の文字。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反
/// - 後: 中の Edit への WM_SETTEXT で渡す文字 @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<Vec<u8>, End>)]
pub(in crate::win::user32) fn chosen_text(user: &mut User, hwnd: Hwnd) -> Result<Vec<u8>, End> {
    let list = list(user, hwnd)?;
    let mut text = list.selected.and_then(|index| list.items.get(index)).cloned().unwrap_or_default();
    text.push(0);
    Ok(text)
}

/// コンボボックス `hwnd` の一覧のメッセージ。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反、長すぎる文字、見えるコンボボックスの選びを替える、[`List::add`] の拒むもの、一覧のメッセージでない番号なら `End`
/// - 後: モジュールの説明の答え。@test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let at = ctx.at();
    let too_many = || state("コンボボックスの項目の数が 32 ビットを超えた");
    match message {
        CB_ADDSTRING => {
            let text = match abi::read_name(ctx.core().process, ctx.env(), Va::new(lparam), TEXT_LIMIT, unsupported(API, User32Case::ControlTextTooLong)).or_raise(at)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            let code_page = ctx.core().code_page;
            // 次の CB_GETCOUNT の数 (今の数 + 1) も 32 ビットに収まることを先に確かめる。
            list(ctx.dll_mut(), hwnd)?.count().and_then(|count| count.checked_add(1)).ok_or_else(too_many)?;
            let place = list(ctx.dll_mut(), hwnd)?.add(text, |first, second| super::super::needs::text_order(first, second, code_page)).map_err(|case| unsupported(API, case))?;
            if list(ctx.dll_mut(), hwnd)?.sorted {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            Ok(Reply::Return(u32::try_from(place).map_err(|_| too_many())?))
        }
        CB_GETCOUNT => Ok(Reply::Return(list(ctx.dll_mut(), hwnd)?.count().ok_or_else(too_many)?)),
        CB_GETCURSEL => Ok(Reply::Return(list(ctx.dll_mut(), hwnd)?.selected().unwrap_or(CB_ERR))),
        CB_GETLBTEXT | CB_GETLBTEXTLEN => {
            let Some(mut bytes) = list(ctx.dll_mut(), hwnd)?.item(wparam).map(<[u8]>::to_vec) else {
                return ctx.fail(WinError::INVALID_INDEX, CB_ERR);
            };
            let len = u32::try_from(bytes.len()).map_err(|_| too_many())?;
            if message == CB_GETLBTEXT {
                bytes.push(0);
                if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_raise(at)? {
                    return Ok(reply);
                }
            }
            Ok(Reply::Return(len))
        }
        CB_SETCURSEL => {
            if super::super::family::shown(ctx.dll(), hwnd) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            let chosen = list(ctx.dll_mut(), hwnd)?.select(wparam);
            let edit = ctx.dll().window(hwnd.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?;
            let tell = Step::Send(Send { hwnd: edit, message: WM_SETTEXT, wparam: Param::Value(0), lparam: Param::Chosen(hwnd), check: Check::Nothing });
            let (steps, answer) = if chosen { (vec![Step::Succeed, tell], wparam) } else { (vec![tell], CB_ERR) };
            seq::run(ctx, at.thread, steps, Done::Value(answer))
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

#[cfg(test)]
mod tests;
