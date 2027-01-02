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
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;

use sake::win::{Reply, state};
use sake::win::callback::{Arg, Then};
use super::input::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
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
/// WM_SETTEXT。
use sake_user32_core::wm::WM_SETTEXT;
/// WM_GETTEXT。
use sake_user32_core::wm::WM_GETTEXT;
/// WM_GETTEXTLENGTH。
use sake_user32_core::wm::WM_GETTEXTLENGTH;
/// WM_CANCELMODE。
const WM_CANCELMODE: u32 = super::family::WM_CANCELMODE;
/// WM_SETFONT。
pub(super) use sake_user32_core::wm::WM_SETFONT;
/// WM_GETFONT。
pub(super) use sake_user32_core::wm::WM_GETFONT;
/// WM_NCDESTROY。
use sake_user32_core::wm::WM_NCDESTROY;
/// WM_GETDLGCODE。
pub(super) use sake_user32_core::wm::WM_GETDLGCODE;
/// STM_SETICON。
const STM_SETICON: u32 = 0x0170;
/// STM_GETICON。
const STM_GETICON: u32 = 0x0171;
/// STM_SETIMAGE。
const STM_SETIMAGE: u32 = 0x0172;
/// STM_GETIMAGE。
const STM_GETIMAGE: u32 = 0x0173;
/// STM_SETIMAGE・STM_GETIMAGE の像の種類 IMAGE_BITMAP。
const IMAGE_BITMAP: u32 = 0;
/// SS_CENTERIMAGE。
const SS_CENTERIMAGE: u32 = 0x0200;
/// EM_SETBKGNDCOLOR。
const EM_SETBKGNDCOLOR: u32 = 0x0443;
/// PBM_SETPOS。
const PBM_SETPOS: u32 = 0x0402;
/// PBM_GETPOS。
const PBM_GETPOS: u32 = 0x0408;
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
    let (is_button, message) = (kind.presses(), kind.numbered(ctx.view().sixteen_bit(), message));
    let style = ctx.dll().window(hwnd.0).map(|window| window.style).absent(Absent::NotFound, 0);
    if matches!(kind, Kind::RichEdit { .. } | Kind::ScrollBar { .. }) {
        return foreign::message(ctx, handle, &kind, (message.0, wparam.0, lparam.0));
    }
    if matches!(kind, Kind::ListBox { .. }) {
        // 16 ビットのプログラムの番地は far の番地。
        let pointer = if sake_user32_core::wow::list_points(message.0) { ctx.view().flat_pointer(lparam.0).ok_or(unsupported(API, User32Case::UnmeasuredControlMessage))? } else { lparam.0 };
        return listbox::message(ctx, handle, (message.0, wparam.0, pointer));
    }
    // コンボボックスの文字は中の Edit の文字 (Windows 実機 guest/dialog.golden の settext・gettext)。
    let text_owner = match kind {
        Kind::ComboBox { .. } => {
            if matches!(message.0, WM_SETTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_SETFONT) {
                ctx.dll().window(hwnd.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?
            } else {
                handle
            }
        }
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } | Kind::ListBox { .. } => handle,
    };
    // 文字を運ぶメッセージの文字種はウィンドウのもの (W 版のダイアログの中のコントロールは UTF-16。guest/dlgtextw.golden)。
    let encoding = ctx.dll().encoding(handle).ok_or(state("コントロールの文字種が無い"))?;
    if extended && matches!(kind, Kind::ComboBox { .. }) && (message.0 == super::accel::WM_COMMAND || combo::answers(message.0)) {
        return combo::edited(ctx, handle, message.0, wparam.0);
    }
    match message.0 {
        WM_SETTEXT => {
            // アイコンの Static の文字を替えたときの絵は測っていない。
            if matches!(kind, Kind::IconStatic { .. }) {
                return Err(unsupported(API, User32Case::UnmeasuredStaticImage));
            }
            if matches!(kind, Kind::Edit { multiline: true, .. }) {
                return Err(unsupported(API, User32Case::EditSetText));
            }
            let shown = ctx.dll().windows.shown(handle);
            let plain = ctx.dll().window(handle.0).is_some_and(|window| kind::plain_edit(&kind, Styles { style: window.style, ex_style: window.ex_style }));
            if shown && !plain && !matches!(kind, Kind::ComboBox { .. } | Kind::Edit { in_combo: true, .. } | Kind::PushButton { .. } | Kind::OwnerButton | Kind::TextStatic) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            // コンボボックスは中の Edit へそのまま送る (Windows 実機 guest/dlgfocus.golden)。
            if matches!(kind, Kind::ComboBox { .. }) {
                return super::api::send(ctx, text_owner, WM_SETTEXT, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result);
            }
            let title = match messages::message_text(ctx, API, encoding, lparam.0)? {
                Ok(title) => title,
                Err(reply) => return Ok(reply),
            };
            if let Kind::Edit { in_combo, .. } = kind {
                return edit::set_text(ctx, handle, title, in_combo);
            }
            ctx.dll_mut().windows.get_mut(text_owner).ok_or(state("文字を持つウィンドウが無い"))?.text = title;
            // 見える押しボタンはすぐに二度、文字の Static は一度描く (Windows 実機 guest/dlgstart.golden・staticset.golden)。
            let mut steps = paint::repaint_steps(ctx.dll(), handle)?;
            steps.extend(if kind.presses() { steps.clone() } else { Vec::new() });
            let thread = ctx.at().thread;
            super::seq::run(ctx, thread, steps, super::seq::Done::Value(TRUE))
        }
        WM_GETTEXT => super::wintext::default_get_text(ctx, encoding, text_owner, wparam.0, lparam.0),
        WM_GETTEXTLENGTH => super::wintext::default_text_length(ctx, encoding, text_owner).map(Reply::Return),
        WM_SETFONT => self::owned::font_message(ctx, (handle, text_owner), &kind, (wparam.0, lparam.0)),
        WM_GETFONT => Ok(Reply::Return(if kind.takes_font() { font } else { 0 })),
        WM_GETDLGCODE => {
            // ボタンと文字の Static は MSG を見ずに答える (guest/dlgspy.golden の down.last と down.wrap)。
            // 外の一行の Edit も、どのメッセージでも同じ符号を答える (guest/editline.golden の dlgcode)。
            let plain = ctx.dll().window(hwnd.0).is_some_and(|window| kind::plain_edit(&kind, Styles { style: window.style, ex_style: window.ex_style }));
            if lparam.0 != 0 && !is_button && !plain && !matches!(kind, Kind::TextStatic | Kind::MessageText) {
                return Err(unsupported(API, User32Case::DialogCodeWithMessage));
            }
            kind.dialog_code().map(Reply::Return).ok_or(unsupported(API, User32Case::UnmeasuredControlMessage))
        }
        WM_ENABLE | WM_CANCELMODE => {
            if message.0 == WM_CANCELMODE {
                if ctx.dll().desktop.capture == Some(handle) {
                    return Err(unsupported(API, User32Case::CancelModeWithCapture));
                }
                return Ok(Reply::Return(0));
            }
            enable::changed(ctx, handle, &kind, wparam.0 != 0)
        }
        super::seq::WM_IME_SETCONTEXT if matches!(kind, Kind::Edit { .. }) => focus::context(ctx, handle, wparam.0 != 0),
        focus::EM_SETSEL | edit::EM_GETSEL | edit::EM_GETLIMITTEXT | focus::EM_GETPASSWORDCHAR if matches!(kind, Kind::Edit { .. }) => edit::message(ctx, handle, message.0, wparam.0, lparam.0),
        edit::EM_SETMARGINS if matches!(kind, Kind::Edit { .. }) => typed::set_margins(ctx, handle, (wparam.0, lparam.0)),
        edit::EM_GETMARGINS if matches!(kind, Kind::Edit { .. }) => typed::get_margins(ctx, handle),
        edit::EM_POSFROMCHAR if matches!(kind, Kind::Edit { .. }) => typed::position_of(ctx, handle, wparam.0),
        WM_DESTROY | WM_NCDESTROY | super::seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        super::retrieve::WM_PAINT => paint::paint_message(ctx, handle),
        // 見えないコントロールの置き直し (プロパティシートの下のボタン) と、押しボタンの移動は、既定の処理が受ける (guest/sheetpage.golden・
        // guest/movebutton.golden)。
        super::input::WM_WINDOWPOSCHANGING | super::input::WM_WINDOWPOSCHANGED | super::api::WM_NCCALCSIZE | super::api::WM_MOVE | super::api::WM_SIZE if matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton) || !ctx.dll().windows.shown(handle) => {
            super::defproc::def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
        }
        // ボタンはマウスを受け、文字と組の枠は下のウィンドウへ通す (Windows 実機 guest/dxclick.golden)。
        super::retrieve::WM_NCHITTEST if kind.mouse(style) == Mouse::Takes => Ok(Reply::Return(super::retrieve::HTCLIENT)),
        super::retrieve::WM_NCHITTEST if kind.mouse(style) == Mouse::Through => Ok(Reply::Return(super::hit::HTTRANSPARENT)),
        // カーソルと活性の問いは既定の処理が親へ渡す (guest/ctlinput.golden・guest/dxclick.golden)。WM_PAINT の始めに受ける
        // WM_NCPAINT も既定の処理へ (guest/sheetshow.golden)。
        super::retrieve::WM_SETCURSOR | super::retrieve::WM_MOUSEACTIVATE | super::defproc::WM_NCPAINT => super::defproc::def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        // ボタンの背景は描くときに全て塗るので、消したと答えるだけ (guest/dlgspy.golden の 0x14 の答え 1)。
        super::defproc::WM_ERASEBKGND if matches!(kind, Kind::OwnerButton) => owner::erased(ctx, handle, wparam.0),
        super::defproc::WM_ERASEBKGND if is_button => Ok(Reply::Return(TRUE)),
        button::WM_CAPTURECHANGED | button::BM_SETDONTCLICK if is_button => Ok(Reply::Return(0)),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS | button::BM_GETCHECK | button::BM_SETCHECK | button::BM_CLICK | button::BM_GETSTATE | button::BM_SETSTATE | button::BM_SETSTYLE
        | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | button::WM_LBUTTONDBLCLK | super::input::WM_KEYDOWN | super::input::WM_KEYUP
            if is_button =>
        {
            button::message(ctx, handle, message.0, (wparam.0, lparam.0))
        }
        // 親の無い Static だけが受ける (Windows 実機 guest/ovlstatic.golden: どちらも 0 を返し、最後のエラーを変えない)。文字の Static は
        // チェックの問いと指定にも 0 を返す (Windows 実機 guest/dlgitem.golden の is.label・check)。
        super::api::WM_UAHDESTROYWINDOW | super::defproc::WM_DWMNCRENDERINGCHANGED | button::BM_GETCHECK | button::BM_SETCHECK if matches!(kind, Kind::TextStatic | Kind::MessageText) => Ok(Reply::Return(0)),
        // RICHEDIT だけのメッセージは Edit では何もせず 0 (Windows 実機 guest/dlgowner.golden の edit.exlimit・edit.background)。キーを離した
        // ときと捕まえを失ったときも 0 (guest/editline.golden)。
        super::richedit::EM_EXLIMITTEXT | EM_SETBKGNDCOLOR | super::input::WM_KEYUP | button::WM_CAPTURECHANGED if matches!(kind, Kind::Edit { .. }) => Ok(Reply::Return(0)),
        // 壊す子 (Windows 実機 guest/editchild.golden の destroy.edit・guest/bootdlg.golden の click: 最後のエラーを変えない)。
        super::api::WM_UAHDESTROYWINDOW if matches!(kind, Kind::Edit { .. } | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. }) => Ok(Reply::Return(0)),
        number if combo::answers(number) && matches!(kind, Kind::ComboBox { .. }) => {
            combo::message(ctx, handle, message.0, wparam.0, lparam.0)
        }
        // 中の Edit の色の問いは、コンボボックスが親へ渡す (Windows 実機 guest/dxmenu.golden: ダイアログに中の Edit のハンドルで届く)。
        super::defproc::WM_CTLCOLOREDIT | super::defproc::WM_CTLCOLORSTATIC if matches!(kind, Kind::ComboBox { .. }) => {
            let parent = ctx.dll().parent_of(handle).ok_or(state("コンボボックスの親が無い"))?;
            super::api::send(ctx, parent, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result)
        }
        // 文字の静的な欄はフォーカスを受けても何もしない (guest/toolframe.golden の dialog static first)。
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS if matches!(kind, Kind::TextStatic) => Ok(Reply::Return(0)),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS if matches!(kind, Kind::Edit { multiline: false, .. }) => focus::edit(ctx, handle, message.0),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS | super::accel::WM_COMMAND | super::input::WM_LBUTTONUP | focus::CB_KILLCOMBOFOCUS if matches!(kind, Kind::ComboBox { .. }) => {
            focus::combo(ctx, handle, message.0, wparam.0, lparam.0)
        }
        super::input::api::WM_CHAR if matches!(kind, Kind::Edit { .. }) => typed::char_message(ctx, handle, wparam.0),
        super::input::WM_KEYDOWN if matches!(kind, Kind::Edit { .. }) => typed::key_down(ctx, handle, wparam.0),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP if matches!(kind, Kind::Edit { .. }) => typed::mouse(ctx, handle, message.0, wparam.0, lparam.0),
        PBM_SETPOS | PBM_GETPOS if matches!(kind, Kind::Progress { .. }) => messages::progress_message(ctx, handle, message.0, wparam.0),
        number if let Kind::ThemedProgress { bar } = &kind && crate::derived::progress::handles(number) => crate::derived::progress::message(ctx, handle, **bar, [number, wparam.0, lparam.0]),
        STM_SETICON | STM_GETICON if matches!(kind, Kind::IconStatic { .. }) => iconstatic::message(ctx, handle, message.0, wparam.0),
        STM_SETIMAGE | STM_GETIMAGE if matches!(kind, Kind::ImageStatic { .. }) => messages::static_image(ctx, handle, message.0, wparam.0, lparam.0),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}
mod foreign;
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
pub(super) mod typed;
pub(super) mod enable;
mod statics;
pub(super) mod focus;
pub(super) mod hide;
pub(super) mod bar;
pub(super) mod look;
pub(super) mod messages;
pub(super) mod paint;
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
