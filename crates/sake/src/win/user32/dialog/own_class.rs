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
use super::super::syscolor::{Color, system_color};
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

/// WM_CTLCOLOR* の既定の、DC の背景の色とブラシの色の番号 (文字の色はどれも COLOR_WINDOWTEXT)。
///
/// # 契約
/// - 拒む: WM_CTLCOLORSCROLLBAR (点の模様のブラシ) と WM_CTLCOLOR* の他は `None`
/// - 後: WM_CTLCOLOREDIT と WM_CTLCOLORLISTBOX は COLOR_WINDOW、他は COLOR_3DFACE @test(sake::guests ctlpaint::the_default_host_matches_windows) @kani(user_dialog_color_messages)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<Color>)]
pub(in crate::win::user32) const fn color_of(message: u32) -> Option<Color> {
    match message {
        0x0133 | 0x0134 => Some(Color::Window),
        0x0132 | 0x0135 | 0x0136 | 0x0138 => Some(Color::Face3d),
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
    let back = color_of(message)?.index();
    super::super::needs::set_dc_colors(ctx, Hgdi(dc), system_color(Color::WindowText.index()), system_color(back));
    Some(super::super::needs::system_brush(ctx, back))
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

/// ダイアログ `hwnd` の WM_ERASEBKGND: 自分へ WM_CTLCOLORDLG を送り、答えのブラシで DC `dc` のクライアントを塗る。
///
/// # 契約
/// - 拒む: 列を進められなければ `End`
/// - 後: 塗って TRUE @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
///
/// 篩型で絞らない: DC のハンドルはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn erase(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let ask = Send { hwnd, message: WM_CTLCOLORDLG, wparam: Param::Value(dc), lparam: Param::Value(hwnd.0), check: Check::Fill { hwnd, dc } };
    seq::run(ctx, thread, vec![Step::Send(ask)], Done::Value(TRUE))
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
        WM_ERASEBKGND => erase(ctx, hwnd, wparam),
        _ if same_as_window(message) => super::super::defproc::def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::OwnClassDialogMessage)),
    }
}
