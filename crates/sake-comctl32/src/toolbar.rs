//! ToolbarWindow32 のウィンドウの手続き (sakecomctl32 の ToolbarProc)。
//!
//! Windows 実機 (guest/toolbar.golden・toolbar6.golden) で測った決まり: 作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送り、
//! CCS_TOP と (TBSTYLE_FLAT なら) TBSTYLE_TRANSPARENT を様式に足し、CCS_NORESIZE がなければ親の幅と自分の高さに広がる。
//! CCS_NODIVIDER がなければ上の 2 画素は非クライアント。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Dll, TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake_comctl32_core::toolbar::{self, Counted, Rows, Toolbar};
use sake_save::Save;
use sake_user32::User;

use crate::cases::Comctl32Case;
use crate::{Comctl32, Next, creating};

mod buttons;
mod draw;
mod painting;
mod ex;
mod proc;

pub(crate) use ex::APIS;
pub(crate) use painting::screen;
pub(crate) use proc::toolbar_proc;

const API: &str = "ToolbarProc";

/// SWP_NOZORDER | SWP_NOACTIVATE。
const PLACING: u32 = 0x0014;

/// ウィンドウ一つの帯。
#[derive(Debug, Save)]
pub struct Bar {
    /// ボタンと画像の並び。
    state: Toolbar,
    /// 帯の書体。
    font: u32,
    /// 書体が WM_SETFONT で渡されたアプリのものか (帯は消さない)。
    lent: bool,
    /// TB_GETSTYLE の答える様式: 作成の後の窓の様式で、WM_STYLECHANGED だけが替える。ShowWindow の WS_VISIBLE の上げ下げは
    /// 映らない (guest/toolbarshow.golden の style)。
    style: u32,
}

/// 手続きが呼んだ user32 の関数の後ですること。
#[derive(Clone, Copy, Debug, Save)]
pub enum Stage {
    /// DefWindowProcW の答えを返す。
    Defaulted,
    /// 親の WM_NOTIFYFORMAT が戻ったので大きさを決める。
    Notified(u32),
    /// SetWindowPos が戻ったので `answer` を返す。
    Placed(u32),
    /// CreateToolbarEx の CreateWindowExW が戻った ([`ex::created`])。
    Created(ex::Pending),
    /// 描画の中で呼んだ関数が戻った ([`painting::resumed`])。
    Painting(painting::Step),
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `stage`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests toolbar::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = args.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::Toolbar(stage)) }))
}

/// ウィンドウ `hwnd` の帯。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その帯 @test(sake::guests toolbar::the_default_host_matches_windows)
fn bar(comctl32: &mut Comctl32, hwnd: u32) -> Result<&mut Bar, End> {
    comctl32.toolbars.get_mut(&hwnd).ok_or(unsupported(API, Comctl32Case::ToolbarWindow))
}

/// 帯 `hwnd` の窓の様式。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 様式 @test(sake::guests toolbar::the_default_host_matches_windows)
fn window_style(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<u32, End> {
    ctx.under().user.window(hwnd).map(|window| window.style).ok_or(unsupported(API, Comctl32Case::ToolbarWindow))
}

/// 帯が自分で大きさを決めるなら SetWindowPos を呼び、戻ったら `answer`。
///
/// # 契約
/// - 拒む: 親が無いなら `End`
/// - 後: CCS_NORESIZE なら `answer`、他は親の幅と `counted` の [`Toolbar::height`] の大きさに左上へ置く @test(sake::guests toolbar::the_default_host_matches_windows)
fn settle(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, counted: Counted, answer: u32) -> Result<Reply, End> {
    let style = window_style(ctx, hwnd)?;
    let Some(height) = bar(ctx.dll_mut(), hwnd)?.state.height(style, counted) else {
        return Ok(Reply::Return(answer));
    };
    let Some(sake_user32::Family::Child { parent, .. }) = ctx.under().user.window(hwnd).map(|window| window.family) else {
        return Err(unsupported(API, Comctl32Case::ToolbarWindow));
    };
    let (width, rows) = sake_user32::screen::client_size(&ctx.under().user, parent).ok_or(unsupported(API, Comctl32Case::ToolbarWindow))?;
    let room = Rows { parent: i32::try_from(rows).map_err(|_| unsupported(API, Comctl32Case::ToolbarWindow))?, tall: height };
    let top = sake_comctl32_core::toolbar::top(style, room).cast_unsigned();
    let height = u32::try_from(height).map_err(|_| unsupported(API, Comctl32Case::ToolbarWindow))?;
    user32(ctx, "SetWindowPos", vec![hwnd, 0, 0, top, width, height, PLACING], Stage::Placed(answer))
}

/// [`user32`] で呼んだ関数が戻った。
///
/// # 契約
/// - 拒む: [`settle`] の拒むものなら `End`
/// - 後: [`Stage`] の通り @test(sake::guests toolbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`settle`] の失敗
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Defaulted => Ok(Reply::Return(result)),
        Stage::Notified(hwnd) => settle(ctx, hwnd, Counted::Images, 0),
        Stage::Placed(answer) => Ok(Reply::Return(answer)),
        Stage::Created(pending) => ex::created(ctx, pending, result),
        Stage::Painting(step) => painting::resumed(ctx, step, result),
    }
}
