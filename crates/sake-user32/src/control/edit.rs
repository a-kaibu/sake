//! Edit の文字の選択と、文字を替えたときの知らせ。
//!
//! Windows 実機 (guest/dlgfocus.golden):
//! - EM_SETSEL は 1 を返す。始めが -1 なら前の選択の終わりに揃えて解き、他は文字の長さに収めて小さい方を始めにする (負の値も長さより
//!   大きい値と同じ)。最後のエラーは、フォーカスのある Edit では 0、無い Edit では ERROR_ACCESS_DENIED になる。
//! - EM_GETSEL は始めと終わりを下位と上位の語に持つ値を返し、渡した番地へ始めと終わりを書く。
//! - WM_SETTEXT は選択を解き、空でない文字なら最後のエラーを 0 にして、親へ EN_UPDATE と EN_CHANGE を送る (隠れていても、使えなくても、
//!   文字が変わらなくても。808 の guest/editchild.ja-golden)。コンボボックスの中の Edit は知らせない。
//!
//! 手続きを替えていない Edit の番地は、GetWindowLongA が user32.dll の入口 (EditProcA)、SetWindowLongA の答えが中の手続き (ntdll.dll、ここでは
//! ControlProc) で、違う。どちらも CallWindowProcA で呼べ、EditProcA を据え直した後は両方とも EditProcA を返す (808 で editfocus として測った。
//! docs/measured/user32.md)。

use sake_user32_core::control::calc::{selection_word};
use sake_user32_core::template::Styles;
use sake::end::End;
use sake::guest::Va;
use sake::text::Wide;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::{User, needs};
use sake_gdi32::Hgdi;
use crate::seq::{self, Done, Effect, Step};
use crate::{Hwnd, Role};
use sake::win::{Reply, state};

use sake_user32_core::selection::Selection;

use super::focus::{EM_GETPASSWORDCHAR, EM_SETSEL, notice};
use super::{Control, Kind};

/// EM_GETSEL。
pub(crate) const EM_GETSEL: u32 = 0x00B0;
/// EM_SETMARGINS。
pub(crate) const EM_SETMARGINS: u32 = 0x00D3;
/// EM_GETMARGINS。
pub(crate) const EM_GETMARGINS: u32 = 0x00D4;
/// EM_POSFROMCHAR。
pub(crate) const EM_POSFROMCHAR: u32 = 0x00D6;
/// EM_GETLIMITTEXT。
pub(crate) const EM_GETLIMITTEXT: u32 = 0x00D5;
/// ES_PASSWORD。
const ES_PASSWORD: u32 = 0x0020;
/// EN_CHANGE。
pub(crate) const EN_CHANGE: u32 = 0x0300;
/// EN_UPDATE。
pub(crate) const EN_UPDATE: u32 = 0x0400;
/// 作ったばかりの Edit が受け取る文字の数の上限。
const LIMIT: u32 = 30000;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// Edit `hwnd` の選択を替える。
///
/// # 契約
/// - 拒む: Edit でなければ内部の不変条件の違反
/// - 後: 選択が `new` @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 失敗: 変えうる user.windows — 書き換えられる形で借りる。どのウィンドウも変えない
pub(super) fn select(user: &mut User, hwnd: Hwnd, new: Selection) -> Result<(), End> {
    let Some(Role::Control(Control { kind: Kind::Edit { selection, .. }, .. })) = user.roles.of_mut(hwnd) else {
        return Err(state("選択を持つ Edit が無い"));
    };
    *selection = new;
    Ok(())
}

/// Edit `edit` の WM_SETTEXT で文字を `text` に替える。`in_combo` はコンボボックスの中の Edit か。
///
/// # 契約
/// - 拒む: Edit でなければ内部の不変条件の違反
/// - 後: 文字を替えて選択を解き、空でない文字なら最後のエラーを 0 にし、コンボボックスの外なら親へ EN_UPDATE と EN_CHANGE を送って TRUE @test(sake::guests dlgfocus::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Wide, bool) -> Result<Reply, End>)]
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, text: Wide, in_combo: bool) -> Result<Reply, End> {
    let empty = text.is_empty();
    select(ctx.dll_mut(), edit, Selection::default())?;
    ctx.dll_mut().windows.get_mut(edit).ok_or(state("文字を持つ Edit が無い"))?.text = text;
    // 見える Edit は後で描き直す (キャレットは描き直すと点く)。
    let mut steps = if ctx.dll().windows.shown(edit) { vec![Step::Effect(Effect::Invalidate(edit))] } else { Vec::new() };
    if !empty {
        steps.push(Step::Succeed);
    }
    if !in_combo {
        steps.push(notice(ctx.dll(), edit, EN_UPDATE)?);
        steps.push(notice(ctx.dll(), edit, EN_CHANGE)?);
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// Edit `edit` の選択と伏せ字のメッセージ。
///
/// # 契約
/// - 拒む: Edit でなければ内部の不変条件の違反、測っていない見える Edit の選択を替えるなら `VisibleControlRepaint`、ASCII でない文字の途中の位置、
///   伏せ字の Edit、他のメッセージなら `UnmeasuredControlMessage`
/// - 後: モジュールの説明の答え。EM_GETPASSWORDCHAR は 0、EM_GETLIMITTEXT は 30000 @test(sake::guests dlgfocus::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 選択の片方を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let (window, control) = super::paint::control(ctx.dll(), edit)?;
    let Kind::Edit { selection, .. } = control.kind else {
        return Err(state("選択を持つ Edit が無い"));
    };
    let unmeasured = || unsupported(API, User32Case::UnmeasuredControlMessage);
    let len = u32::try_from(window.text.units().len()).map_err(|_| state("Edit の文字の長さが 32 ビットを超えた"))?;
    let ascii = window.text.units().iter().all(|unit| *unit < 0x80);
    // 二バイトの文字の途中を指せる位置は、文字の両端だけにする。
    let placed = |selection: Selection| ascii || <[u32; 2]>::from(selection.ends()).iter().all(|end| *end == 0 || *end == len);
    match message {
        EM_SETSEL => {
            let new = selection.chosen(wparam..lparam, len);
            if !placed(new) {
                return Err(unmeasured());
            }
            let shown = ctx.dll().windows.shown(edit);
            let thread = ctx.at().thread;
            let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(edit);
            // 見える Edit では、コンボボックスの中ならフォーカスを失った後に選択を解くとき (Windows 実機 guest/dlgstart.golden)、外の一行の
            // Edit なら加えてフォーカスのあるとき (guest/editline.golden) だけを測った。
            let plain = super::kind::plain_edit(&control.kind, Styles { style: window.style, ex_style: window.ex_style });
            if shown && !(focused && plain) && (focused || new.ends().0 != new.ends().1) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            select(ctx.dll_mut(), edit, new)?;
            ctx.set_last_error(if focused { WinError::SUCCESS } else { WinError::ACCESS_DENIED })?;
            let steps = if shown { super::paint::line_steps(ctx.dll(), edit)? } else { Vec::new() };
            seq::run(ctx, thread, steps, Done::Value(TRUE))
        }
        EM_GETSEL => {
            let (from, to) = selection.ends();
            let answer = selection_word(&(from..to)).ok_or_else(unmeasured)?;
            if !ascii && to != 0 {
                return Err(unmeasured());
            }
            let at = ctx.at();
            for (addr, value) in [(wparam, from), (lparam, to)] {
                if addr != 0 && let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &value.to_le_bytes()).or_raise(at)? {
                    return Ok(reply);
                }
            }
            Ok(Reply::Return(answer))
        }
        EM_GETLIMITTEXT => Ok(Reply::Return(LIMIT)),
        EM_GETPASSWORDCHAR if window.style & ES_PASSWORD == 0 => Ok(Reply::Return(0)),
        _ => Err(unmeasured()),
    }
}

/// `hwnd` の手続きが user32 の Edit のものの、一行でコンボボックスの中でない Edit か (GWL_WNDPROC が user32 の入口になる)。
///
/// # 契約
/// - 後: 上の通りなら真 @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn own_edit(user: &User, hwnd: Hwnd) -> bool {
    let edit = matches!(user.roles.of(hwnd), Role::Control(Control { kind: Kind::Edit { multiline: false, in_combo: false, .. }, .. }));
    edit && super::own_control(user, hwnd).is_some()
}

/// Edit `hwnd` の文字の左と右の余白 (画素)。コンボボックスの中は左の余白だけを測った。
///
/// # 契約
/// - 拒む: Edit でないか、余白を測っていないフォントなら `End`
/// - 後: 外の Edit は、WM_SETFONT の無ければ (0, 0)、他は [`needs::borderless_edit_margins`]。中の Edit は [`needs::edit_margin`] と 0 @test(sake::guests editline::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows)
pub(super) fn margins(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(i32, i32), End> {
    let (_, state) = super::paint::control(ctx.dll(), hwnd)?;
    if let (Kind::Edit { .. }, Some(word)) = (&state.kind, state.margins) {
        let [a, b, c, d] = word.to_le_bytes();
        return Ok((i32::from(u16::from_le_bytes([a, b])), i32::from(u16::from_le_bytes([c, d]))));
    }
    let font = Hgdi(state.font);
    let refuse = |error| unsupported(super::paint::API, crate::dialog::font_case(error));
    match state.kind {
        Kind::Edit { in_combo: false, .. } if state.font == 0 => Ok((0, 0)),
        Kind::Edit { in_combo: false, .. } => needs::borderless_edit_margins(ctx, font).map_err(refuse),
        Kind::Edit { in_combo: true, .. } => needs::edit_margin(ctx, font).map(|left| (left, 0)).map_err(refuse),
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. } | Kind::GroupBox | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } | Kind::ListBox { .. } => Err(sake::win::state("余白を問うコントロールが Edit でない")),
    }
}
