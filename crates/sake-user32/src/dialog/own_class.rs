//! ダイアログの欄 (DLGWINDOWEXTRA) を持つゲストのクラスのウィンドウの DefDlgProcA。
//!
//! Windows 実機 (guest/bootdlg.golden・guest/ctlpaint.golden の default): ダイアログの状態は無く、
//! WM_GETFONT・WM_GETDLGCODE・WM_PARENTNOTIFY は 0。DM_GETDEFID も、DM_SETDEFID を受けていなければ 0 (guest/ctlinput.golden)。WM_ERASEBKGND は自分へ WM_CTLCOLORDLG を送り、答えのブラシで塗って 1。
//! 初めて活性になる WM_ACTIVATE はフォーカスを動かさず 0。活性でなくなる WM_ACTIVATE は、フォーカスのある子から一周して既定の押しボタンを
//! 既定でなくし、0 (guest/dlgspy.golden)。WM_CTLCOLOR* は DC の色を置き、システムの色のブラシを返す (最後のエラーは変えない)。

use sake_user32_core::le::dword;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use crate::User;
use sake::win::Reply;
use super::super::control::{WM_GETDLGCODE, WM_GETFONT};
use super::super::defproc::WM_ERASEBKGND;
use super::super::child::WM_PARENTNOTIFY;
use super::super::input::WA_INACTIVE;
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::super::syscolor::{Color, system_color};
use super::super::Hwnd;
use super::{DM_GETDEFID, DWLP_DLGPROC, DWLP_MSGRESULT, put_word};

/// WM_ACTIVATE。
const WM_ACTIVATE: u32 = 0x0006;
/// WM_CTLCOLORDLG。
pub(crate) const WM_CTLCOLORDLG: u32 = 0x0136;
/// DLGWINDOWEXTRA。
const DLGWINDOWEXTRA: usize = 30;

/// WM_CTLCOLOR* の既定の、DC の背景の色とブラシの色の番号 (文字の色はどれも COLOR_WINDOWTEXT)。
///
/// # 契約
/// - 拒む: WM_CTLCOLORSCROLLBAR (点の模様のブラシ) と WM_CTLCOLOR* の他は `None`
/// - 後: WM_CTLCOLOREDIT と WM_CTLCOLORLISTBOX は COLOR_WINDOW、他は COLOR_3DFACE @test(sake::guests ctlpaint::the_default_host_matches_windows) @kani(user_dialog_color_messages)
#[must_use]
pub(crate) const fn color_of(message: u32) -> Option<Color> {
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
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Option<u32>)]
pub(crate) fn color_brush(ctx: &mut Ctx<'_, '_, User>, message: u32, dc: u32) -> Option<u32> {
    if message == 0x0137 {
        super::super::needs::set_dc_colors(ctx, Hgdi(dc), system_color(Color::Face3d.index()), system_color(20));
        return Some(crate::control::scrollbar::track_brush(ctx));
    }
    let back = color_of(message)?.index();
    super::super::needs::set_dc_colors(ctx, Hgdi(dc), system_color(Color::WindowText.index()), system_color(back));
    Some(super::super::needs::system_brush(ctx, back))
}

/// DefWindowProcA と同じと測ったメッセージか (guest/bootdlg.golden・guest/ctlpaint.golden の手続きが受けたもの)。
///
/// # 契約
/// - 後: 作成・枠・活性・表示・描画・破棄と WM_COMMAND・WM_DWMNCRENDERINGCHANGED なら真 @test(sake::guests bootdlg::the_default_host_matches_windows)
#[must_use]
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
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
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
/// - 失敗: 変えうる ctx — 色を置くか列を始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn default(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "DefDlgProcA";
    let thread = ctx.at().thread;
    let guest = ctx.dll().roles.of(hwnd).guest_class();
    let user = ctx.dll_mut();
    user.windows.get(&hwnd).ok_or(unsupported(API, User32Case::DefDlgNonDialog))?;
    let extra = user.words.extra_mut(hwnd);
    if !guest || extra.len() < DLGWINDOWEXTRA {
        return Err(unsupported(API, User32Case::DefDlgNonDialog));
    }
    if dword(extra, DWLP_DLGPROC) != 0 {
        return Err(unsupported(API, User32Case::OwnClassDialogProc));
    }
    put_word(extra, DWLP_MSGRESULT, 0);
    let left = user.marks.deactivations(hwnd) != 0;
    if let Some(brush) = color_brush(ctx, message, wparam) {
        return Ok(Reply::Return(brush));
    }
    match message {
        WM_ACTIVATE if wparam & 0xFFFF == WA_INACTIVE => {
            let steps: Vec<crate::seq::Step> = sake_user32_core::dialog::navigate::left_acts(ctx.dll(), thread, hwnd).into_iter().map(super::end::step).collect();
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
        _ if same_as_window(message) => super::super::defproc::def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(unsupported(API, User32Case::OwnClassDialogMessage)),
    }
}
