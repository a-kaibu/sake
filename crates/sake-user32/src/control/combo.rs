//! ComboBox の一覧 (CB_*) と、中の Edit。
//!
//! Windows 実機 (guest/dxmenu.golden の combo): CBS_SORT の一覧は CB_ADDSTRING の文字を並びの順の所に入れてその位置を返す。
//! CB_SETCURSEL は項目を選んで中の Edit へその文字の WM_SETTEXT を送り、選んだ位置を返す。番号が -1 なら選びを解いて空の文字を、
//! 他の一覧の外の番号なら選びを変えずに今の選びの文字を送って、-1 を返す (guest/dlgfocus.golden)。
//! CB_GETLBTEXT・CB_GETLBTEXTLEN は終わりの NUL を除いた長さで、番号が一覧の外なら -1 (受け取る場所を変えない)。
//! CB_GETLBTEXT・CB_GETLBTEXTLEN の一覧の外の番号は最後のエラーを ERROR_INVALID_INDEX にし、CBS_SORT の CB_ADDSTRING と選べた CB_SETCURSEL は 0 にする。

use sake_user32_core::control::calc::{high_word};
use sake_num::{Absent, OrAbsent};

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};

use sake::text::Wide;
use crate::Encoding;
use sake_user32_core::dialog::layout::{self, ComboEdit};
use sake_user32_core::template::Styles;

use super::super::dialog::{Shape, insert};
use super::super::family::Family;
use super::super::{Hwnd, Rect, Role};
use super::{Control, Kind, SystemClass, TEXT_LIMIT, WM_SETTEXT};
use sake_user32_core::control::list::List;
use super::super::seq::{self, Check, Done, Param, Send, Step};

pub(crate) use sake_user32_core::control::messages::{CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_SETCURSEL};
pub(super) use sake_user32_core::control::messages::{CB_GETLBTEXT, CB_GETLBTEXTLEN};
/// CB_ERR。
pub(crate) const CB_ERR: u32 = u32::MAX;

/// ComboBoxEx32 の中のコンボボックス `combo` の WM_COMMAND と一覧のメッセージ。
///
/// # 契約
/// - 拒む: 一覧のメッセージ (項目は外の ComboBoxEx32 が持つ) と、Edit の変化の他の WM_COMMAND なら `End`
/// - 後: EN_CHANGE は親へ CBN_EDITCHANGE を送り、EN_UPDATE は 0 @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn edited(ctx: &mut Ctx<'_, '_, User>, combo: Hwnd, message: u32, wparam: u32) -> Result<Reply, End> {
    const EN_CHANGE: u32 = super::edit::EN_CHANGE;
    const EN_UPDATE: u32 = super::edit::EN_UPDATE;
    const CBN_EDITCHANGE: u32 = 5;
    match (message, high_word(wparam)) {
        (super::super::accel::WM_COMMAND, EN_UPDATE) => Ok(Reply::Return(0)),
        (super::super::accel::WM_COMMAND, EN_CHANGE) => {
            let steps = vec![super::focus::notice(ctx.dll(), combo, CBN_EDITCHANGE)?];
            let thread = ctx.at().thread;
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        _ => Err(unsupported("ControlProc", User32Case::UnmeasuredControlMessage)),
    }
}

/// CB_ADDSTRING の文字を、一覧の持つ ANSI コードページのバイトにする。
///
/// # 契約
/// - 拒む: 長すぎる文字は `ControlTextTooLong`、W 版の文字がコードページにできなければ `TitleNotAnsi`
/// - 後: バイトか、読めなければ access violation の答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests comboshow::the_default_host_matches_windows)
fn added_text(ctx: &mut Ctx<'_, '_, User>, combo: Hwnd, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    const API: &str = "ControlProc";
    let at = ctx.at();
    if ctx.dll().encoding(combo) != Some(Encoding::Wide) {
        return abi::read_name(ctx.core().process, ctx.env(), Va::new(addr), TEXT_LIMIT, unsupported(API, User32Case::ControlTextTooLong)).or_raise(at);
    }
    match abi::read_wide(ctx.core().process, ctx.env(), Va::new(addr), TEXT_LIMIT).or_raise(at)? {
        Ok(Some(text)) => crate::wintext::ansi(ctx, API, &text).map(Ok),
        Ok(None) => Err(unsupported(API, User32Case::ControlTextTooLong)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// ComboBox の中の Edit を作るもの。
pub(crate) struct InnerEdit {
    /// コンボボックスの様式。
    pub styles: Styles,
    /// コンボボックスのウィンドウの長方形。
    pub window: Rect,
    /// Edit の始めの文字。
    pub text: Wide,
    /// Edit の書体。
    pub font: u32,
}

/// コンボボックス `combo` の中の Edit を作る。
///
/// # 契約
/// - 拒む: ウィンドウの番号が尽きれば `Limit`
/// - 後: 開くボタンの幅を残した Edit を子にする @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests combomake::the_default_host_matches_windows)
pub(crate) fn insert_edit(ctx: &mut Ctx<'_, '_, User>, instance: u32, combo: Hwnd, edit: InnerEdit) -> Result<(), End> {
    let InnerEdit { styles, window, text, font } = edit;
    let ComboEdit { at, style } = layout::combo_edit(styles, window);
    let shape = Shape {
        class: SystemClass::Edit, style, ex_style: 0, window: at, client: at, text,
        family: Family::Child { parent: combo, id: super::COMBO_EDIT_ID },
        role: Role::Control(Control::new(Kind::Edit { multiline: false, in_combo: true, selection: sake_user32_core::selection::Selection::default() }, font)),
    };
    insert(ctx, instance, shape)?;
    Ok(())
}

/// コンボボックス `hwnd` の一覧。
fn list(user: &mut User, hwnd: Hwnd) -> Result<&mut List, End> {
    match user.roles.of_mut(hwnd) {
        Some(Role::Control(Control { kind: Kind::ComboBox { list, .. }, .. })) => Ok(list),
        Some(Role::Guest | Role::Derived(_) | Role::Screen | Role::Dialog(_) | Role::Control(_)) | None => Err(state("一覧を持つコンボボックスが無い")),
    }
}

/// コンボボックス `hwnd` の選んだ項目の文字と終わりの NUL。選んでいなければ空の文字。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反
/// - 後: 中の Edit への WM_SETTEXT で渡す文字 @test(sake::guests dlgfocus::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<Vec<u8>, End>)]
pub(crate) fn chosen_text(user: &mut User, hwnd: Hwnd) -> Result<Vec<u8>, End> {
    Ok(list(user, hwnd)?.chosen_text())
}

/// コンボボックス `combo` の選んだ項目の文字を、受け手 `edit` の文字種で渡すバイト。
///
/// # 契約
/// - 拒む: [`chosen_text`] の拒むもの
/// - 後: [`chosen_text`] のバイト。W 版の受け手には UTF-16 @test(sake::guests dlgfocus::the_default_host_matches_windows) @test(sake::guests comboshow::the_default_host_matches_windows)
pub(crate) fn chosen_for(ctx: &mut Ctx<'_, '_, User>, combo: Hwnd, edit: Hwnd) -> Result<Vec<u8>, End> {
    let bytes = chosen_text(ctx.dll_mut(), combo)?;
    if ctx.dll().encoding(edit) != Some(Encoding::Wide) {
        return Ok(bytes);
    }
    Ok(crate::wintext::title(ctx, &bytes)?.into_units().into_iter().flat_map(u16::to_le_bytes).collect())
}

/// コンボボックス `hwnd` の一覧のメッセージ。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反、長すぎる文字、見えるコンボボックスの選びを替える、[`List::add`] の拒むもの、一覧のメッセージでない番号なら `End`
/// - 後: モジュールの説明の答え。@test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let at = ctx.at();
    let too_many = || state("コンボボックスの項目の数が 32 ビットを超えた");
    match message {
        CB_ADDSTRING => {
            let text = match added_text(ctx, hwnd, lparam)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            let code_page = ctx.core().code_page;
            // 次の CB_GETCOUNT の数 (今の数 + 1) も 32 ビットに収まることを先に確かめる。
            list(ctx.dll_mut(), hwnd)?.count().and_then(|count| count.checked_add(1)).ok_or_else(too_many)?;
            let place = list(ctx.dll_mut(), hwnd)?.add(text, |first, second| super::super::needs::text_order(first, second, code_page)).map_err(|case| unsupported(API, case))?;
            if list(ctx.dll_mut(), hwnd)?.sorted() {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            Ok(Reply::Return(u32::try_from(place).map_err(|_| too_many())?))
        }
        CB_GETCOUNT => Ok(Reply::Return(list(ctx.dll_mut(), hwnd)?.count().ok_or_else(too_many)?)),
        CB_GETCURSEL => Ok(Reply::Return(list(ctx.dll_mut(), hwnd)?.selected().absent(Absent::Unset, CB_ERR))),
        CB_GETLBTEXT | CB_GETLBTEXTLEN => {
            let Some(mut bytes) = list(ctx.dll_mut(), hwnd)?.item(wparam).map(<[u8]>::to_vec) else {
                return ctx.fail(WinError::INVALID_INDEX, CB_ERR);
            };
            let wide = ctx.dll().encoding(hwnd) == Some(Encoding::Wide);
            let len = if wide {
                let units = crate::wintext::title(ctx, &bytes)?.into_units();
                let len = u32::try_from(units.len()).map_err(|_| too_many())?;
                bytes = units.into_iter().flat_map(u16::to_le_bytes).collect();
                len
            } else {
                u32::try_from(bytes.len()).map_err(|_| too_many())?
            };
            if message == CB_GETLBTEXT {
                // 終わりの 0 は文字種の一単位。
                if wide {
                    bytes.push(0);
                }
                bytes.push(0);
                if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_raise(at)? {
                    return Ok(reply);
                }
            }
            Ok(Reply::Return(len))
        }
        CB_SETCURSEL => {
            if ctx.dll().windows.shown(hwnd) {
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

