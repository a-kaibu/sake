//! ComboBox と Edit の、フォーカスを得て失うときの動き。
//!
//! Windows 実機 (guest/dlgfocus.golden):
//! - ComboBox は得たフォーカスを中の Edit へ渡す。
//! - 中の Edit は、得ると WM_COMMAND (EN_SETFOCUS) を、失うと [`CB_KILLCOMBOFOCUS`] を ComboBox へ送る。
//! - コンボボックスの外の Edit と RICHEDIT (guest/sfxpress.golden) は、親へ EN_SETFOCUS と EN_KILLFOCUS を送る。
//! - ComboBox は、中の Edit が得ると Edit の文字の全体を選んで親へ CBN_SETFOCUS を、失うと一覧を閉じる動き (自分への WM_LBUTTONUP と
//!   CBN_SELENDCANCEL)、Edit の選択の解除、CBN_KILLFOCUS の順に送る。CBN_KILLFOCUS の間は最後のエラーが
//!   EM_SETSEL の ERROR_ACCESS_DENIED のままで、終わると 0。

use crate::seq::Words;
use sake::end::End;
use sake::run::CodePage;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use crate::accel::WM_COMMAND;
use crate::input::WM_LBUTTONUP;
use crate::seq::{self, Done, Effect, Send, Step, WM_KILLFOCUS, WM_SETFOCUS};
use crate::{Family, Hwnd};
use sake::win::{Reply, state};

use super::Kind;

/// 中の Edit がフォーカスを失ったことを ComboBox へ知らせる、システムの中だけの番号。
pub(super) const CB_KILLCOMBOFOCUS: u32 = 0x0167;
/// EM_SETSEL。
pub(crate) const EM_SETSEL: u32 = 0x00B1;
/// EM_GETPASSWORDCHAR。
pub(super) const EM_GETPASSWORDCHAR: u32 = 0x00D2;
/// 全体を選ぶ EM_SETSEL の終わり。
const WHOLE_TEXT: u32 = 0x7FFF_FFFF;
/// EN_SETFOCUS。
const EN_SETFOCUS: u32 = 0x0100;
/// EN_KILLFOCUS。
const EN_KILLFOCUS: u32 = 0x0200;
/// CBN_SETFOCUS。
const CBN_SETFOCUS: u32 = 3;
/// CBN_KILLFOCUS。
const CBN_KILLFOCUS: u32 = 4;
/// CBN_SELENDCANCEL。
const CBN_SELENDCANCEL: u32 = 10;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// コントロール `hwnd` の、親への WM_COMMAND (知らせ `code`)。
///
/// # 契約
/// - 拒む: 子でなければ内部の不変条件の違反
/// - 後: 番号と知らせを合わせた wParam と、コントロールのハンドルの lParam の WM_COMMAND @test(sake::guests dlgfocus::the_default_host_matches_windows)
///
/// 篩型で絞らない: 知らせの番号はどの値でも (合わせるだけ)
pub(super) fn notice(user: &User, hwnd: Hwnd, code: u32) -> Result<Step, End> {
    let Some(Family::Child { parent, id }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("知らせを送るコントロールの親が無い"));
    };
    Ok(Step::Send(Send::values(parent, Words { message: WM_COMMAND, wparam: code << 16 | (id & 0xFFFF), lparam: hwnd.0 })))
}

/// 一行の Edit か RICHEDIT `edit` の、フォーカスのメッセージ。
///
/// # 契約
/// - 拒む: 得たのが見えるもので [`super::paint::plain_edit`] でなければ `VisibleControlRepaint`、親が無ければ内部の不変条件の違反、他のメッセージなら `UnmeasuredControlMessage`
/// - 後: モジュールの説明の知らせを送って 0 @test(sake::guests dlgfocus::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせを送る途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (他は断る)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(crate) fn edit(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, message: u32) -> Result<Reply, End> {
    let shown = crate::family::shown(ctx.dll(), edit);
    let (window, control) = super::paint::control(ctx.dll(), edit)?;
    let plain = super::paint::plain_edit(&control.kind, window.style, window.ex_style);
    let chosen = plain && matches!(control.kind, Kind::Edit { selection, .. } if selection.ends().0 != selection.ends().1);
    if message == WM_SETFOCUS && shown && !plain {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    match message {
        WM_SETFOCUS => super::caret::place(ctx, edit),
        WM_KILLFOCUS => super::caret::discard(ctx, edit)?,
        _ => {}
    }
    let in_combo = matches!(super::paint::control(ctx.dll(), edit)?.1.kind, Kind::Edit { in_combo: true, .. });
    let step = match message {
        WM_SETFOCUS => notice(ctx.dll(), edit, EN_SETFOCUS)?,
        WM_KILLFOCUS if !in_combo => notice(ctx.dll(), edit, EN_KILLFOCUS)?,
        WM_KILLFOCUS => {
            let combo = ctx.dll().parent_of(edit).ok_or(state("中の Edit のコンボボックスが無い"))?;
            Step::Send(Send::values(combo, Words { message: CB_KILLCOMBOFOCUS, wparam: 0, lparam: 0 }))
        }
        _ => return Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    };
    // 見える Edit は、キャレットを置いた後に描き直してから知らせる (Windows 実機 guest/editline.golden)。
    let mut steps = if message == WM_SETFOCUS && shown { super::paint::line_steps(ctx.dll(), edit)? } else { Vec::new() };
    // 選択のある Edit は、フォーカスを失うと後で描き直す (選択は見せない。guest/editline.golden)。
    if message == WM_KILLFOCUS && shown && chosen {
        steps.push(Step::Effect(Effect::Invalidate(edit)));
    }
    steps.push(step);
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// Edit `edit` の WM_IME_SETCONTEXT: 入力文脈を得るとき、日本語の IME のある Windows (guest/dlgfocus.ja-golden) では自分に伏せ字の
/// 文字を問い、IME の無い Windows (guest/dlgfocus.golden) では問わない。
///
/// # 契約
/// - 拒む: 送れなければ `End`
/// - 後: 日本語の Windows で `active` なら自分へ EM_GETPASSWORDCHAR を送って 0、他は 0 @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn context(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, active: bool) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let asks = active && ctx.core().code_page == CodePage::Japanese;
    let steps = if asks { vec![Step::Send(Send::values(edit, Words { message: EM_GETPASSWORDCHAR, wparam: 0, lparam: 0 }))] } else { Vec::new() };
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// ComboBox `combo` の、フォーカスにかかわるメッセージ。
///
/// # 契約
/// - 拒む: 中の Edit が無ければ内部の不変条件の違反、見えるなら `VisibleControlRepaint`、測っていない引数なら `UnmeasuredControlMessage`
/// - 後: モジュールの説明の動きをして 0 @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (測っていないものは断る)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn combo(ctx: &mut Ctx<'_, '_, User>, combo: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let edit = ctx.dll().window(combo.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?;
    if matches!(message, WM_SETFOCUS | WM_COMMAND) && crate::family::shown(ctx.dll(), combo) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let steps = match message {
        WM_SETFOCUS => vec![Step::Focus(edit)],
        WM_KILLFOCUS if wparam == edit.0 => Vec::new(),
        WM_LBUTTONUP if wparam == 0 && lparam == u32::MAX => Vec::new(),
        WM_COMMAND if wparam >> 16 == EN_SETFOCUS && lparam == edit.0 => {
            vec![Step::Send(Send::values(edit, Words { message: EM_SETSEL, wparam: 0, lparam: WHOLE_TEXT })), notice(ctx.dll(), combo, CBN_SETFOCUS)?]
        }
        CB_KILLCOMBOFOCUS => vec![
            Step::Send(Send::values(combo, Words { message: WM_LBUTTONUP, wparam: 0, lparam: u32::MAX })),
            notice(ctx.dll(), combo, CBN_SELENDCANCEL)?,
            Step::Send(Send::values(edit, Words { message: EM_SETSEL, wparam: 0, lparam: 0 })),
            notice(ctx.dll(), combo, CBN_KILLFOCUS)?,
            Step::Succeed,
        ],
        _ => return Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    };
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(0))
}
