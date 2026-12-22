//! ダイアログの欄 (DLGWINDOWEXTRA) を持つゲストのクラスのウィンドウの DefDlgProcA。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden の default): ダイアログの状態は無く、
//! WM_GETFONT・WM_GETDLGCODE・WM_PARENTNOTIFY は 0。DM_GETDEFID も、DM_SETDEFID を受けていなければ 0 (guest/ctlinput.golden)。WM_ERASEBKGND は自分へ WM_CTLCOLORDLG を送り、答えのブラシで塗って 1。
//! 初めて活性になる WM_ACTIVATE はフォーカスを動かさず 0。活性でなくなる WM_ACTIVATE は、フォーカスのある子から一周して既定の押しボタンを
//! 既定でなくし、0 (guest/dlgspy.golden)。WM_CTLCOLOR* は DC の色を置き、システムの色のブラシを返す (最後のエラーは変えない)。

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::user32::User;
use crate::win::Reply;
use super::super::control::{WM_GETDLGCODE, WM_GETFONT};
use super::super::defproc::WM_ERASEBKGND;
use super::super::child::WM_PARENTNOTIFY;
use super::super::input::WA_INACTIVE;
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::super::syscolor::system_color;
use super::super::{Hwnd, Role};
use super::{DWLP_DLGPROC, DWLP_MSGRESULT, extra_word, put_word};

/// WM_ACTIVATE。
const WM_ACTIVATE: u32 = 0x0006;
/// WM_CTLCOLORDLG。
pub(in crate::win::user32) const WM_CTLCOLORDLG: u32 = 0x0136;
/// DM_GETDEFID。
pub(super) const DM_GETDEFID: u32 = 0x0400;
/// DLGWINDOWEXTRA。
const DLGWINDOWEXTRA: usize = 30;
/// COLOR_WINDOW。
const COLOR_WINDOW: u8 = 5;
/// COLOR_WINDOWTEXT。
const COLOR_WINDOWTEXT: u8 = 8;
/// COLOR_3DFACE。
const COLOR_3DFACE: u8 = 15;

/// WM_CTLCOLOR* の既定の、DC の背景の色とブラシの色の番号 (文字の色はどれも COLOR_WINDOWTEXT)。
///
/// # 契約
/// - 拒む: WM_CTLCOLORSCROLLBAR (点の模様のブラシ) と WM_CTLCOLOR* の他は `None`
/// - 後: WM_CTLCOLOREDIT と WM_CTLCOLORLISTBOX は COLOR_WINDOW、他は COLOR_3DFACE @test(sake::guests ctlpaint::the_default_host_matches_windows) @kani(user_dialog_color_messages)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<u8>)]
pub(super) const fn color_index(message: u32) -> Option<u8> {
    match message {
        0x0133 | 0x0134 => Some(COLOR_WINDOW),
        0x0132 | 0x0135 | 0x0136 | 0x0138 => Some(COLOR_3DFACE),
        _ => None,
    }
}

/// WM_CTLCOLOR* `message` の既定の処理: DC `dc` に色を置き、システムの色のブラシを返す (DefWindowProcA と DefDlgProcA で同じ)。
///
/// # 契約
/// - 拒む: [`color_index`] の拒むメッセージなら `None` で何も変えない
/// - 後: DC の文字の色が COLOR_WINDOWTEXT、背景の色が [`color_index`] の色で、そのブラシ @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests defctl::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番号とハンドルはどの値でも (表を引いて置くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Option<u32>)]
pub(in crate::win::user32) fn color_brush(ctx: &mut Ctx<'_, '_, User>, message: u32, dc: u32) -> Option<u32> {
    let index = color_index(message)?;
    super::super::needs::set_dc_colors(ctx, Hgdi(dc), system_color(COLOR_WINDOWTEXT), system_color(index));
    Some(super::super::needs::system_brush(ctx, index))
}

/// DefWindowProcA と同じと測ったメッセージか (guest/bootdlg.golden・guest/ctlpaint.golden の手続きが受けたもの)。
///
/// # 契約
/// - 後: 作成・枠・活性・表示・描画・破棄と WM_COMMAND・WM_DWMNCRENDERINGCHANGED なら真 @test(sake::guests bootdlg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
const fn same_as_window(message: u32) -> bool {
    matches!(
        message,
        0x0001 | 0x0002 | 0x0003 | 0x0005 | 0x000F | 0x0018 | 0x001C | 0x0020 | 0x0021 | 0x0024 | 0x0046 | 0x0047 | 0x007F | 0x0081 | 0x0082 | 0x0083 | 0x0084 | 0x0085 | 0x0086 | 0x0090 | 0x0111 | 0x0200 | 0x0201 | 0x0202 | 0x031F
    )
}

/// ゲストのクラスのウィンドウ `hwnd` の DefDlgProcA。
///
/// # 契約
/// - 拒む: ダイアログの欄の無いウィンドウ、DWLP_DLGPROC を置いたウィンドウ、測っていないメッセージなら `End`
/// - 後: DWLP_MSGRESULT を 0 にし、モジュールの説明の答え @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を置くか列を始めた後で止まる
///
/// 篩型で絞らない: メッセージの番号と引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn default(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "DefDlgProcA";
    let thread = ctx.at().thread;
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(unsupported(API, User32Case::DefDlgNonDialog))?;
    if window.role != Role::Guest || window.extra.len() < DLGWINDOWEXTRA {
        return Err(unsupported(API, User32Case::DefDlgNonDialog));
    }
    if extra_word(&window.extra, DWLP_DLGPROC) != 0 {
        return Err(unsupported(API, User32Case::OwnClassDialogProc));
    }
    put_word(&mut window.extra, DWLP_MSGRESULT, 0);
    let left = window.deactivations != 0;
    if let Some(brush) = color_brush(ctx, message, wparam) {
        return Ok(Reply::Return(brush));
    }
    match message {
        WM_ACTIVATE if wparam & 0xFFFF == WA_INACTIVE => {
            let steps = super::navigate::left_steps(ctx.dll(), thread, hwnd);
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        WM_ACTIVATE => {
            // 活性でなくなったときに覚えたフォーカスを戻す振る舞いは測っていない。
            if left {
                return Err(unsupported(API, User32Case::DialogReactivated));
            }
            Ok(Reply::Return(0))
        }
        WM_GETFONT | WM_GETDLGCODE | WM_PARENTNOTIFY | DM_GETDEFID => Ok(Reply::Return(0)),
        WM_ERASEBKGND => {
            let send = Send { hwnd, message: WM_CTLCOLORDLG, wparam: Param::Value(wparam), lparam: Param::Value(hwnd.0), check: Check::Fill { hwnd, dc: wparam } };
            seq::run(ctx, thread, vec![Step::Send(send)], Done::Value(TRUE))
        }
        _ if same_as_window(message) => super::super::defproc::def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::OwnClassDialogMessage)),
    }
}
