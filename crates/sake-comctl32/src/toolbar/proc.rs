//! ToolbarProc のメッセージの振り分け。

use super::draw::Cover;
use super::painting::{self, Aim, FLAT};
use crate::screen::{self, Face};
use super::*;

/// WM_CREATE・WM_DESTROY・WM_MOVE・WM_SIZE・WM_PAINT・WM_ERASEBKGND・WM_GETTEXT・WM_SHOWWINDOW。
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_GETTEXT: u32 = 0x000D;
const WM_PAINT: u32 = 0x000F;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_SETFONT: u32 = 0x0030;
const WM_GETFONT: u32 = 0x0031;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
/// GWL_STYLE (-16)。
const GWL_STYLE: u32 = 0xFFFF_FFF0;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_PARENTNOTIFY: u32 = 0x0210;
/// WM_NOTIFYFORMAT と NF_QUERY。
pub(super) const NOTIFY_FORMAT: u32 = 0x0055;
pub(super) const NOTIFY_QUERY: u32 = 3;
const TB_GETBUTTON: u32 = 0x0417;
const TB_BUTTONCOUNT: u32 = 0x0418;
const TB_GETITEMRECT: u32 = 0x041D;
const TB_BUTTONSTRUCTSIZE: u32 = 0x041E;
const TB_AUTOSIZE: u32 = 0x0421;
const TB_GETROWS: u32 = 0x0428;
const TB_SETIMAGELIST: u32 = 0x0430;
const TB_GETIMAGELIST: u32 = 0x0431;
const TB_GETSTYLE: u32 = 0x0439;
const TB_GETBUTTONSIZE: u32 = 0x043A;
const TB_GETTEXTROWS: u32 = 0x043D;
const TB_ADDBUTTONSW: u32 = 0x0444;
const TB_GETMAXSIZE: u32 = 0x0453;
const TB_GETEXTENDEDSTYLE: u32 = 0x0455;
const TB_GETPADDING: u32 = 0x0456;
/// TBBUTTON の大きさ (32 ビット)。
const BUTTON_BYTES: u32 = sake_comctl32_core::toolbar::BUTTON_BYTES;

/// ToolbarWindow32 の手続き。
///
/// # 契約
/// - 拒む: 画面に出す描画のメッセージ、測っていないメッセージ、WM_CREATE を受けていない帯への TB_* のメッセージ、記録した形でない引数なら `End`
/// - 後: 作成・破棄・位置のメッセージは DefWindowProcW と同じ、TB_* は帯の状態を読み書きする @test(sake::guests toolbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだ user32 の関数の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn toolbar_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let (window, value, pointer) = (hwnd.0, wparam.0, lparam.0);
    match message.0 {
        WM_CREATE => buttons::create(ctx, window, pointer),
        WM_NCCALCSIZE => buttons::frame(ctx, window, pointer),
        WM_NCDESTROY => {
            if let Some(Bar { font, lent: false, .. }) = ctx.dll_mut().toolbars.remove(&window) {
                sake_user32::controls::delete(&mut ctx.on::<User>(), sake_gdi32::Hgdi(font));
            }
            Ok(Reply::Return(0))
        }
        WM_STYLECHANGED if value == GWL_STYLE => {
            let at = pointer.checked_add(4).ok_or(unsupported(API, Comctl32Case::ToolbarMessage))?;
            let new = match ctx.read_or_raise::<u32>(Va::new(at))? {
                Ok(new) => new,
                Err(reply) => return Ok(reply),
            };
            bar(ctx.dll_mut(), window)?.style = new;
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_NCCREATE | WM_DESTROY | WM_MOVE | WM_GETTEXT | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW | WM_PARENTNOTIFY | NOTIFY_FORMAT => {
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_SIZE => Ok(Reply::Return(0)),
        WM_NCPAINT => super::draw::frame(ctx, window),
        WM_PAINT if value == 0 => {
            bar(ctx.dll_mut(), window)?;
            screen::begin(ctx, window, Face::Toolbar)
        }
        WM_PAINT => {
            bar(ctx.dll_mut(), window)?;
            painting::start(ctx, (window, value), Aim::Sent)
        }
        // 版 6 の平らな帯は何も塗らず、平らでない帯はウィンドウの大きさを面の色で塗る (guest/toolbarshow6.golden)。
        WM_ERASEBKGND if value != 0 && bar(ctx.dll_mut(), window)?.state.version6 => {
            if window_style(ctx, window)? & FLAT == 0 {
                super::draw::face(ctx, window, value, Cover::Window)?;
            }
            Ok(Reply::Return(TRUE))
        }
        WM_ERASEBKGND if value != 0 => painting::start(ctx, (window, value), Aim::Erase),
        // 文字の大きさはボタンを足すときの書体で測るので、ボタンのある帯の書体の差し替えは記録していない。
        WM_SETFONT if value != 0 && bar(ctx.dll_mut(), window)?.state.buttons.is_empty() => {
            let held = bar(ctx.dll_mut(), window)?;
            let (old, lent) = (core::mem::replace(&mut held.font, value), core::mem::replace(&mut held.lent, true));
            if !lent {
                sake_user32::controls::delete(&mut ctx.on::<User>(), sake_gdi32::Hgdi(old));
            }
            Ok(Reply::Return(0))
        }
        WM_GETFONT => Ok(Reply::Return(bar(ctx.dll_mut(), window)?.font)),
        TB_BUTTONSTRUCTSIZE if value == BUTTON_BYTES => {
            bar(ctx.dll_mut(), window)?.state.sized = true;
            Ok(Reply::Return(0))
        }
        TB_SETIMAGELIST if value == 0 && bar(ctx.dll_mut(), window)?.state.system.is_none() => buttons::images(ctx, window, pointer),
        TB_GETIMAGELIST if value == 0 && bar(ctx.dll_mut(), window)?.state.system.is_none() => Ok(Reply::Return(bar(ctx.dll_mut(), window)?.state.images)),
        TB_ADDBUTTONSW => buttons::add(ctx, window, value, pointer),
        TB_AUTOSIZE => settle(ctx, window, Counted::Labels, 0),
        TB_BUTTONCOUNT => {
            let count = bar(ctx.dll_mut(), window)?.state.buttons.len();
            Ok(Reply::Return(u32::try_from(count).map_err(|_| unsupported(API, Comctl32Case::ToolbarMessage))?))
        }
        TB_GETBUTTON => buttons::button(ctx, window, value, pointer),
        TB_GETITEMRECT => buttons::item(ctx, window, value, pointer),
        TB_GETMAXSIZE => buttons::maximum(ctx, window, pointer),
        TB_GETBUTTONSIZE => {
            let size = bar(ctx.dll_mut(), window)?.state.button_size();
            Ok(Reply::Return(sake_comctl32_core::toolbar::packed(size)))
        }
        TB_GETPADDING => {
            bar(ctx.dll_mut(), window)?;
            Ok(Reply::Return(sake_comctl32_core::toolbar::packed(sake_comctl32_core::toolbar::PADDING)))
        }
        TB_GETROWS | TB_GETTEXTROWS => {
            bar(ctx.dll_mut(), window)?;
            Ok(Reply::Return(1))
        }
        TB_GETSTYLE => Ok(Reply::Return(bar(ctx.dll_mut(), window)?.style)),
        TB_GETEXTENDEDSTYLE => {
            bar(ctx.dll_mut(), window)?;
            Ok(Reply::Return(0))
        }
        _ => Err(unsupported(API, Comctl32Case::ToolbarMessage)),
    }
}
