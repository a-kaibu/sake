//! システムのコントロール (Static・Button・Edit・ComboBox と comctl32 の msctls_progress32) と、ダイアログのクラス #32770。
//!
//! コントロールの手続きはホストの [`control_proc`] (sakeuser32.dll の ControlProc の入口) で、ダイアログの手続きは user32 の
//! DefDlgProcA の入口。ゲストはその番地を GetWindowLongA (GWL_WNDPROC) で読んで CallWindowProcA で呼べ、ホストが送る
//! メッセージも同じ入口を通る。
//!
//! Windows 実機 (guest/dialog.golden) で測った作り方:
//! - ComboBox は WS_VSCROLL を外し、持ち主の描かない (CBS_OWNERDRAW* の無い) ものに CBS_HASSTRINGS を足す。高さはフォントの
//!   tmHeight + 8 で、テンプレートの高さは開いた一覧の高さ。CBS_DROPDOWN は番号 1001 の Edit の子 (様式 WS_CHILD | WS_VISIBLE |
//!   0x200 | ES_NOHIDESEL、CBS_AUTOHSCROLL なら ES_AUTOHSCROLL) を (3, 3) から右に SM_CXVSCROLL と 3、下に 3 を残して置く。
//! - msctls_progress32 は WS_BORDER を外し、WS_EX_CLIENTEDGE と WS_EX_WINDOWEDGE を外して WS_EX_STATICEDGE を足す。
//! - ダイアログ (DS_3DLOOK) の子は WS_BORDER を外して WS_EX_CLIENTEDGE を足す (Static・Button・Edit。msctls_progress32 はその後で
//!   WS_EX_CLIENTEDGE を WS_EX_STATICEDGE に替える)。
//! - SS_ETCHEDHORZ・SS_ETCHEDVERT と SS_SUNKEN の Static は WS_EX_STATICEDGE を足す。SS_ETCHEDHORZ は高さを 2 に、幅を 2 減らし、
//!   SS_ETCHEDVERT は幅を 2 に、高さを 2 減らす。SS_ETCHEDFRAME と SS_GRAYFRAME は枠を足さない (guest/dialog.golden の edge)。
//! - SS_BITMAP と刻んだ線の Static は WM_SETFONT を覚えない (WM_GETFONT が 0)。
//! - WM_GETDLGCODE: Static は DLGC_STATIC、押しボタンは DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON、既定の押しボタンは
//!   DLGC_BUTTON | DLGC_DEFPUSHBUTTON、Edit は DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS (複数行は DLGC_WANTALLKEYS も)、
//!   ComboBox は DLGC_WANTCHARS | DLGC_WANTARROWS、msctls_progress32 は 0。
//! - CB_ADDSTRING は足した位置 (0 から)、CB_GETCOUNT は数。PBM_SETPOS は前の位置、PBM_GETPOS は今の位置。

use sake_user32_core::template::Styles;
use sake_user32_core::control::route::{Act, Control as Seen, Extended, Received, act};
use sake_user32_core::defwindow::Capture;
use sake_user32_core::setforeground::Visibility;
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;

use sake::win::{Reply, state};
use sake::win::callback::{Arg, Then};
use super::{Hwnd, Role};

/// コントロールの手続きの名前 (sakeuser32.dll の表の行、crates/sake-user32/src/host.rs)。
pub(super) const CONTROL_PROC: &str = "ControlProc";
/// ComboBox の手続きの名前 (引き継いだクラスのウィンドウも受ける。[`super::derived::combo`])。
pub(super) const COMBO_PROC: &str = "ComboBoxProc";
pub(super) use sake_user32_core::bar::SM_CXVSCROLL;
pub(super) use sake_user32_core::control::kind;
pub(super) use sake_user32_core::control::style::{
    BS_DEFPUSHBUTTON, COMBO_EDIT_ID, COMBO_EXTRA_HEIGHT, PBS_SMOOTH, SS_NOPREFIX, SS_TYPEMASK, WS_EX_CLIENTEDGE, WS_EX_STATICEDGE, WS_VISIBLE,
};

/// WM_DESTROY。
use sake_user32_core::wm::WM_DESTROY;
/// WM_ENABLE。
const WM_ENABLE: u32 = super::family::WM_ENABLE;
use sake_user32_core::wm::{WM_SETTEXT, WM_GETTEXT, WM_GETTEXTLENGTH, WM_NCDESTROY};
pub(super) use sake_user32_core::wm::{WM_SETFONT, WM_GETFONT, WM_GETDLGCODE};
use sake_user32_core::control::messages::{STM_GETICON, STM_GETIMAGE};
/// STM_SETIMAGE・STM_GETIMAGE の像の種類 IMAGE_BITMAP。
const IMAGE_BITMAP: u32 = 0;
/// SS_CENTERIMAGE。
const SS_CENTERIMAGE: u32 = 0x0200;
/// PBM_SETPOS。
use sake_user32_core::control::messages::PBM_SETPOS;
/// コントロールの文字の長さの上限 (それを超える文字は読まない)。
const TEXT_LIMIT: usize = 0x7FFF;

/// コントロールの手続き (sakeuser32.dll の ControlProc)。
///
/// # 契約
/// - 拒む: コントロールでないウィンドウ、測っていないメッセージ、ボタンと文字の Static の他への NULL でない lParam の WM_GETDLGCODE、見えるコントロールの描き直し、
///   複数行の Edit の WM_SETTEXT、長すぎる文字なら `End`
/// - 後: 文字を替えて TRUE・文字を写して長さ・長さ・フォントを覚えて 0・覚えたフォント・ダイアログの符号・CB_ADDSTRING の位置と
///   CB_GETCOUNT の数・PBM_SETPOS の前の位置と PBM_GETPOS の位置・像の Static の STM_SETIMAGE の前の像と STM_GETIMAGE の像、WM_ENABLE・WM_CANCELMODE・WM_DESTROY・WM_NCDESTROY は 0、Edit への EM_EXLIMITTEXT・EM_SETBKGNDCOLOR は 0 @test(sake::guests dlgowner::the_default_host_matches_windows)
///   (コンボボックスの文字は中の Edit のもの) @test(sake::guests dialog::the_default_host_matches_windows)。文字の Static の WM_UAHDESTROYWINDOW・WM_DWMNCRENDERINGCHANGED は 0 @test(sake::guests ovlstatic::the_default_host_matches_windows) @test(sake::guests staticset::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn control_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let handle = hwnd;
    let Role::Control(control) = ctx.dll().roles.of(hwnd) else {
        return Err(unsupported(API, User32Case::ControlProcOnOtherWindow));
    };
    let (kind, font, extended) = (control.kind.clone(), control.font, control.extended);
    // 見えない親の子だけが受ける ([`hide::change`])。既定の処理は何もしない。
    if message.0 == hide::WM_SHOWWINDOW {
        return Ok(Reply::Return(0));
    }
    let message = kind.numbered(ctx.view().sixteen_bit(), message);
    let seen = seen(ctx.dll(), handle, &kind, extended);
    let act = act(seen, Received { message: message.0, lparam: lparam.0 }).map_err(|case| unsupported(API, case))?;
    // コンボボックスの文字は中の Edit の文字 (Windows 実機 guest/dialog.golden の settext・gettext)。
    let text_owner = if matches!(kind, Kind::ComboBox { .. }) && matches!(act, Act::SetText | Act::GetText | Act::TextLength | Act::SetFont) {
        ctx.dll().window(hwnd.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?
    } else {
        handle
    };
    // 文字を運ぶメッセージの文字種はウィンドウのもの (W 版のダイアログの中のコントロールは UTF-16。guest/dlgtextw.golden)。
    let encoding = ctx.dll().encoding(handle).ok_or(state("コントロールの文字種が無い"))?;
    match act {
        Act::Nothing => Ok(Reply::Return(0)),
        Act::Agree => Ok(Reply::Return(TRUE)),
        Act::ComboGone => ctx.fail(sake::win::error::WinError::SUCCESS, 0),
        Act::Foreign => foreign::message(ctx, handle, &kind, (message.0, wparam.0, lparam.0)),
        Act::ListBox => {
            // 16 ビットのプログラムの番地は far の番地。
            let pointer = if sake_user32_core::wow::list_points(message.0) { ctx.view().flat_pointer(lparam.0).ok_or(unsupported(API, User32Case::UnmeasuredControlMessage))? } else { lparam.0 };
            listbox::message(ctx, handle, (message.0, wparam.0, pointer))
        }
        Act::ComboEdited => combo::edited(ctx, handle, message.0, wparam.0),
        Act::SetText => text::set(ctx, handle, seen, (text_owner, encoding), (wparam.0, lparam.0)),
        Act::GetText => super::wintext::default_get_text(ctx, encoding, text_owner, wparam.0, lparam.0),
        Act::TextLength => super::wintext::default_text_length(ctx, encoding, text_owner).map(Reply::Return),
        Act::SetFont if matches!(kind, Kind::ComboBox { .. }) && !extended => fit::font(ctx, handle, text_owner, (wparam.0, lparam.0)),
        Act::SetFont => self::owned::font_message(ctx, (handle, text_owner), &kind, (wparam.0, lparam.0)),
        Act::GetFont => Ok(Reply::Return(if kind.takes_font() { font } else { 0 })),
        Act::DialogCode(code) => Ok(Reply::Return(code)),
        Act::Enable => enable::changed(ctx, handle, &kind, wparam.0 != 0),
        Act::ImeContext => focus::context(ctx, handle, wparam.0 != 0),
        Act::EditMessage => edit::message(ctx, handle, message.0, wparam.0, lparam.0),
        Act::SetMargins => typed::set_margins(ctx, handle, (wparam.0, lparam.0)),
        Act::GetMargins => typed::get_margins(ctx, handle),
        Act::PosFromChar => typed::position_of(ctx, handle, wparam.0),
        Act::Paint => paint::paint_message(ctx, handle),
        Act::DefaultProc => super::defproc::def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        Act::HitClient => Ok(Reply::Return(super::retrieve::HTCLIENT)),
        Act::HitTransparent => Ok(Reply::Return(super::hit::HTTRANSPARENT)),
        Act::OwnerErase => owner::erased(ctx, handle, wparam.0),
        Act::Button => button::message(ctx, handle, message.0, (wparam.0, lparam.0)),
        Act::ComboList => combo::message(ctx, handle, message.0, wparam.0, lparam.0),
        Act::ComboShape => fit::query(ctx, handle, message.0, wparam.0, lparam.0),
        Act::ColorFromParent => {
            let parent = ctx.dll().parent_of(handle).ok_or(state("コンボボックスの親が無い"))?;
            super::api::send(ctx, parent, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result)
        }
        Act::EditFocus => focus::edit(ctx, handle, message.0),
        Act::ComboFocus => focus::combo(ctx, handle, message.0, wparam.0, lparam.0),
        Act::Char => typed::char_message(ctx, handle, wparam.0),
        Act::KeyDown => typed::key_down(ctx, handle, wparam.0),
        Act::Mouse => typed::mouse(ctx, handle, message.0, wparam.0, lparam.0),
        Act::Progress => messages::progress_message(ctx, handle, message.0, wparam.0),
        Act::ThemedProgress => {
            let Kind::ThemedProgress { bar } = &kind else { return Err(state("版 6 の棒でない")) };
            crate::derived::progress::message(ctx, handle, **bar, [message.0, wparam.0, lparam.0])
        }
        Act::IconStatic => iconstatic::message(ctx, handle, message.0, wparam.0),
        Act::ImageStatic => messages::static_image(ctx, handle, message.0, wparam.0, lparam.0),
    }
}

/// 判断が問う、コントロール `handle` の今の様子。
fn seen<'a>(user: &User, handle: Hwnd, kind: &'a Kind, extended: bool) -> Seen<'a> {
    let styles = user.window(handle.0).map(|window| Styles { style: window.style, ex_style: window.ex_style }).absent(Absent::NotFound, Styles { style: 0, ex_style: 0 });
    Seen {
        kind,
        styles,
        shown: if user.windows.shown(handle) { Visibility::Visible } else { Visibility::Hidden },
        capture: if user.desktop.capture == Some(handle) { Capture::Held } else { Capture::Free },
        extended: if extended { Extended::Inside } else { Extended::Outside },
    }
}
mod foreign;
mod text;
mod listbox;
pub(super) mod iconstatic;
pub(super) mod pressing;
pub(super) mod scrollbar;
mod framed;
mod owner;
mod radio;
pub use sake_user32_core::control::kind::Kind;
pub use sake_user32_core::control::plan::plan;
pub use sake_user32_core::control::{Control, Surroundings};
pub(crate) use sake_user32_core::control::Mouse;
pub(crate) use owner::{item_bytes as owner_bytes, steps as owner_steps};
pub(super) mod caret;
pub(super) mod button;
pub(super) mod edit;
pub(super) mod child;
pub(super) mod combo;
mod fit;
pub(super) mod typed;
pub(super) mod enable;
mod statics;
pub(super) mod focus;
pub(super) mod hide;
pub(super) mod bar;
pub(super) mod look;
pub(super) mod messages;
pub(super) mod paint;
mod label;
pub(crate) mod tinted;
pub(super) mod order;
mod own;
pub use self::own::OwnControl;
pub(super) use self::own::{dialog_proc_gate, own_control, own_dialog, send_dialog, send_dialog_exact};
pub(super) mod remove;
mod owned;
pub(super) use self::owned::edits_text;
pub(super) use self::owned::set_font;

mod system;
pub use self::system::SystemClass;
pub(super) use self::system::{ensure_class, system_class};
mod top;
pub(super) use self::top::create_top_static;

#[cfg(kani)]
mod proofs;
