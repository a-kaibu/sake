//! RebarProc のメッセージの振り分け。

use super::*;
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_GETTEXT: u32 = 0x000D;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_PARENTNOTIFY: u32 = 0x0210;
/// NF_QUERY。
const NF_QUERY: u32 = 3;
const RB_SETBARINFO: u32 = 0x0404;
const RB_GETRECT: u32 = 0x0409;
const RB_INSERTBANDW: u32 = 0x040A;
const RB_GETBANDCOUNT: u32 = 0x040C;
const RB_GETROWCOUNT: u32 = 0x040D;
const RB_GETROWHEIGHT: u32 = 0x040E;
const RB_GETBARHEIGHT: u32 = 0x041B;
const RB_GETBANDINFOW: u32 = 0x041C;

/// WM_NCCREATE: 版 6 は WS_BORDER を外して DefWindowProcW に渡す。
///
/// # 契約
/// - 拒む: 記録していない様式なら `End`
/// - 後: 状態を作り DefWindowProcW @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
fn born(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, [value, structure]: [u32; 2]) -> Result<Reply, End> {
    let creating::Creating { style, version6 } = match creating::creating(ctx, structure)? {
        Ok(creating) => creating,
        Err(reply) => return Ok(reply),
    };
    let own = rebar::style(style, version6).ok_or(unsupported(API, Comctl32Case::RebarStyle))?;
    let window = ctx.under_mut().user.windows.get_mut(Hwnd(hwnd)).ok_or(unsupported(API, Comctl32Case::RebarWindow))?;
    window.style = rebar::added(rebar::Styles { window: window.style, created: style, kept: own });
    ctx.dll_mut().rebars.insert(hwnd, Rebar { version6, ..Rebar::default() });
    user32(ctx, "DefWindowProcW", vec![hwnd, WM_NCCREATE, value, structure], Stage::Defaulted)
}

/// ReBarWindow32 の手続き。
///
/// # 契約
/// - 拒む: wParam が 0 の描画のメッセージ、測っていないメッセージと引数、状態の無いウィンドウへの RB_* なら `End`
/// - 後: 作成・破棄・位置のメッセージは DefWindowProcW と同じ、RB_* は帯の状態を読み書きする @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだ user32 の関数の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn rebar_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let (window, value, pointer) = (hwnd.0, wparam.0, lparam.0);
    match message.0 {
        WM_NCCREATE => born(ctx, window, [value, pointer]),
        WM_NCCALCSIZE => {
            let style = seen(ctx, window)?.style;
            let [left, top, right, bottom] = match ctx.read_or_raise::<[u32; 4]>(Va::new(pointer))? {
                Ok(words) => words.map(u32::cast_signed),
                Err(reply) => return Ok(reply),
            };
            let framed = rebar::framed(Rect { left, top, right, bottom }, style);
            write(ctx, pointer, [framed.left, framed.top, framed.right, framed.bottom].map(i32::cast_unsigned))?;
            Ok(Reply::Return(0))
        }
        WM_CREATE => {
            let parent = seen(ctx, window)?.parent;
            user32(ctx, "SendMessageW", vec![parent, WM_NOTIFYFORMAT, window, NF_QUERY], Stage::Notified)
        }
        WM_NCDESTROY => {
            ctx.dll_mut().rebars.remove(&window);
            Ok(Reply::Return(0))
        }
        WM_DESTROY | WM_MOVE | WM_GETTEXT | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_NOTIFYFORMAT | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW | WM_PARENTNOTIFY => {
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_SIZE => walk::arrange(ctx, window, true, 0),
        WM_ERASEBKGND if value != 0 => draw::erase(ctx, window, value),
        // 帯の絵は WM_ERASEBKGND が描くので、DC への WM_PAINT は何も描かない。
        WM_PAINT if value != 0 => {
            held(ctx.dll_mut(), window)?;
            Ok(Reply::Return(0))
        }
        RB_SETBARINFO if value == 0 => bands::information(ctx, window, pointer),
        RB_INSERTBANDW => bands::insert(ctx, window, value, pointer),
        RB_GETRECT => bands::rectangle(ctx, window, value, pointer),
        RB_GETBANDINFOW => bands::band(ctx, window, value, pointer),
        RB_GETBANDCOUNT => {
            let count = held(ctx.dll_mut(), window)?.bands.len();
            Ok(Reply::Return(u32::try_from(count).map_err(|_| unsupported(API, Comctl32Case::RebarMessage))?))
        }
        RB_GETROWCOUNT => {
            let placed = bands::placed(ctx, window)?;
            Ok(Reply::Return(u32::try_from(rebar::rows(&placed)).map_err(|_| unsupported(API, Comctl32Case::RebarMessage))?))
        }
        RB_GETROWHEIGHT => {
            let placed = bands::placed(ctx, window)?;
            let found = placed.get(sake::guest::host_len(value)).ok_or(unsupported(API, Comctl32Case::RebarMessage))?.band;
            Ok(Reply::Return(rebar::tall(found).cast_unsigned()))
        }
        RB_GETBARHEIGHT => Ok(Reply::Return(held(ctx.dll_mut(), window)?.height.cast_unsigned())),
        _ => Err(unsupported(API, Comctl32Case::RebarMessage)),
    }
}
