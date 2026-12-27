//! ツールチップ: tooltips_class32 の手続き (sakecomctl32 の ToolTipProc)。
//!
//! Windows 実機 (guest/tooltip.golden) で測った決まり: 作成は様式を足し、持ち主に WM_NOTIFYFORMAT (NF_QUERY) と
//! WM_QUERYUISTATE を順に送る。大きさ 0 で作ると、重なるウィンドウの最小の追跡の大きさになる。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake_comctl32_core::tooltip::{self, Styles, ToolTip};
use sake_save::Save;
use sake_user32::User;

use crate::cases::Comctl32Case;
use crate::{Comctl32, Next};

const API: &str = "ToolTipProc";
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_THEMECHANGED: u32 = 0x031A;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_QUERYUISTATE: u32 = 0x0129;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
/// WM_NOTIFYFORMAT の NF_QUERY。
const NF_QUERY: u32 = 3;
const TTM_SETMAXTIPWIDTH: u32 = 0x0418;

/// 手続きが呼んだ user32 の関数の後ですること。
#[derive(Clone, Copy, Debug, Save)]
pub enum Stage {
    /// 呼んだ関数の答えを返す (DefWindowProcW)。
    Defaulted,
    /// 持ち主の WM_NOTIFYFORMAT が戻ったので WM_QUERYUISTATE を送る。値は持ち主。
    Notified(u32),
    /// 持ち主の WM_QUERYUISTATE が戻ったので 0 を返す。
    Queried,
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `stage`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests tooltip::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = args.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::ToolTip(stage)) }))
}

/// [`user32`] で呼んだ関数が戻った。
///
/// # 契約
/// - 後: [`Stage`] の通り @test(sake::guests tooltip::the_default_host_matches_windows)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Defaulted => Ok(Reply::Return(result)),
        Stage::Notified(owner) => user32(ctx, "SendMessageW", vec![owner, WM_QUERYUISTATE, 0, 0], Stage::Queried),
        Stage::Queried => Ok(Reply::Return(0)),
    }
}

/// ウィンドウ `hwnd` の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests tooltip::the_default_host_matches_windows)
fn held(comctl32: &mut Comctl32, hwnd: u32) -> Result<&mut ToolTip, End> {
    comctl32.tooltips.get_mut(&hwnd).ok_or(unsupported(API, Comctl32Case::TooltipWindow))
}

/// WM_CREATE: 状態を覚えて、持ち主に WM_NOTIFYFORMAT を送る。
///
/// # 契約
/// - 拒む: 持ち主の無いウィンドウなら `End`
/// - 後: 状態を覚え、持ち主の知らせが戻ったら WM_QUERYUISTATE を送る @test(sake::guests tooltip::the_default_host_matches_windows)
fn create(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let Some(sake_user32::Family::Owned { owner }) = ctx.under().user.window(hwnd).map(|window| window.family) else {
        return Err(unsupported(API, Comctl32Case::TooltipWindow));
    };
    ctx.dll_mut().tooltips.insert(hwnd, ToolTip::NEW);
    user32(ctx, "SendMessageW", vec![owner.0, WM_NOTIFYFORMAT, hwnd, NF_QUERY], Stage::Notified(owner.0))
}

/// tooltips_class32 の手続き。
///
/// # 契約
/// - 拒む: 測っていないメッセージと引数、状態の無いウィンドウへの TTM_* なら `End`
/// - 後: 作成・破棄のメッセージは DefWindowProcW と同じ (WM_NCCREATE は様式を足してから)、WM_THEMECHANGED は最後のエラーを 1400、TTM_SETMAXTIPWIDTH は前の値 @test(sake::guests tooltip::the_default_host_matches_windows) @test(sake::guests themepop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだ user32 の関数の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn tooltip_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let (window, value, pointer) = (hwnd.0, wparam.0, lparam.0);
    match message.0 {
        WM_NCCREATE => {
            let worn = |style, ex_style| {
                let worn = tooltip::worn(Styles { style, ex_style });
                (worn.style, worn.ex_style)
            };
            if !sake_user32::controls::restyle(&mut ctx.on::<User>(), window, worn) {
                return Err(unsupported(API, Comctl32Case::TooltipWindow));
            }
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_CREATE => create(ctx, window),
        WM_NCDESTROY => {
            ctx.dll_mut().tooltips.remove(&window);
            Ok(Reply::Return(0))
        }
        WM_GETMINMAXINFO | WM_NCCALCSIZE | WM_DESTROY | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW => {
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        // SetWindowTheme の知らせの後の最後のエラーは ERROR_INVALID_WINDOW_HANDLE (guest/themepop.golden)。
        WM_THEMECHANGED => {
            ctx.set_last_error(WinError::INVALID_WINDOW_HANDLE)?;
            Ok(Reply::Return(0))
        }
        TTM_SETMAXTIPWIDTH => Ok(Reply::Return(held(ctx.dll_mut(), window)?.limit(pointer.cast_signed()).cast_unsigned())),
        _ => Err(unsupported(API, Comctl32Case::TooltipMessage)),
    }
}
