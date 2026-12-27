//! StatusProc のメッセージの振り分け。

use super::*;
use crate::screen::{self, Face};
use sake::win::api::TRUE;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake_comctl32_core::status::Part;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_SETFONT: u32 = 0x0030;
const WM_GETFONT: u32 = 0x0031;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
/// WM_NOTIFYFORMAT と NF_QUERY。
const WM_NOTIFYFORMAT: u32 = 0x0055;
const NF_QUERY: u32 = 3;
const SB_SETPARTS: u32 = 0x0404;
const SB_GETPARTS: u32 = 0x0406;
const SB_GETBORDERS: u32 = 0x0407;
const SB_GETRECT: u32 = 0x040A;
const SB_SETTEXTW: u32 = 0x040B;
const SB_GETTEXTLENGTHW: u32 = 0x040C;
const SB_GETTEXTW: u32 = 0x040D;
const SB_ISSIMPLE: u32 = 0x040E;

/// WM_CREATE: 書体を作り、区画一つの状態を覚えて、親に WM_NOTIFYFORMAT を送る。
///
/// # 契約
/// - 拒む: 記録していない様式、親の無い帯、読めない CREATESTRUCT なら `End`
/// - 後: 状態を覚え、親の知らせが戻ったら帯を置く @test(sake::guests statusbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書体を作った後で止まる
fn create(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, structure: u32) -> Result<Reply, End> {
    let [_, _, _, _, _, _, _, _, style, name, _, _] = match ctx.read_or_raise::<[u32; 12]>(Va::new(structure))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if style != status::STYLE {
        return Err(unsupported(API, Comctl32Case::StatusStyle));
    }
    let text = match parts::units(ctx, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let Some(sake_user32::Family::Child { parent, .. }) = ctx.under().user.window(hwnd).map(|window| window.family) else {
        return Err(unsupported(API, Comctl32Case::StatusWindow));
    };
    let version6 = needs::is_version6(ctx)?;
    let font = sake_user32::controls::create(&mut ctx.on::<User>())?;
    let (tall, leading) = sake_user32::controls::tall_and_leading(&mut ctx.on::<User>(), API, font)?;
    let state = Status { parts: vec![Part { end: -1, text }], font: font.0, lent: false, version6, height: status::height(status::Letters { tall, leading }, version6) };
    ctx.dll_mut().statuses.insert(hwnd, state);
    user32(ctx, "SendMessageW", vec![parent.0, WM_NOTIFYFORMAT, hwnd, NF_QUERY], Stage::Notified(hwnd))
}

/// msctls_statusbar32 の手続き。
///
/// # 契約
/// - 拒む: wParam が 0 の WM_ERASEBKGND、測っていないメッセージと引数、状態の無いウィンドウへの SB_* なら `End`
/// - 後: 作成・破棄・位置のメッセージは DefWindowProcW と同じ、SB_* は帯の状態を読み書きする @test(sake::guests statusbar::the_default_host_matches_windows) @test(sake::guests statusbar6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだ user32 の関数の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn status_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let (window, value, pointer) = (hwnd.0, wparam.0, lparam.0);
    match message.0 {
        WM_CREATE => create(ctx, window, pointer),
        WM_NCDESTROY => {
            if let Some(Status { font, lent: false, .. }) = ctx.dll_mut().statuses.remove(&window) {
                sake_user32::controls::delete(&mut ctx.on::<User>(), sake_gdi32::Hgdi(font));
            }
            Ok(Reply::Return(0))
        }
        WM_NCCREATE | WM_NCCALCSIZE | WM_NCPAINT | WM_DESTROY | WM_MOVE | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW => {
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_SIZE => settle(ctx, window),
        WM_PAINT if value == 0 => {
            held(ctx.dll_mut(), window)?;
            screen::begin(ctx, window, Face::Status)
        }
        WM_PAINT => draw::paint(ctx, window, value),
        WM_ERASEBKGND if value != 0 => draw::erase(ctx, window, value),
        WM_SETFONT => draw::set_font(ctx, window, value),
        WM_GETFONT => Ok(Reply::Return(held(ctx.dll_mut(), window)?.font)),
        SB_SETPARTS => parts::set(ctx, window, value, pointer),
        SB_GETPARTS => parts::ends(ctx, window, value, pointer),
        SB_GETBORDERS if value == 0 => {
            held(ctx.dll_mut(), window)?;
            parts::write(ctx, pointer, status::BORDERS)?;
            Ok(Reply::Return(TRUE))
        }
        SB_GETRECT => parts::rectangle(ctx, window, value, pointer),
        SB_SETTEXTW => parts::set_text(ctx, window, value, pointer),
        SB_GETTEXTLENGTHW if pointer == 0 => parts::text(ctx, window, value, None),
        SB_GETTEXTW => parts::text(ctx, window, value, Some(pointer)),
        SB_ISSIMPLE => {
            held(ctx.dll_mut(), window)?;
            Ok(Reply::Return(0))
        }
        _ => Err(unsupported(API, Comctl32Case::StatusMessage)),
    }
}
