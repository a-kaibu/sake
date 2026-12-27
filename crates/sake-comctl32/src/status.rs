//! 状態の帯: `CreateStatusWindowW` と msctls_statusbar32 の手続き (sakecomctl32 の StatusProc)。
//!
//! Windows 実機 (guest/statusbar.golden・statusbar6.golden) で測った決まり: 作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送り、帯は
//! 親の下の端に親の幅で置く。WM_SIZE (親が大きさを変えた後にアプリが送る) と帯を動かした後も、同じ所へ戻る。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::args::{Flags, Hwnd, Number};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake_comctl32_core::status::{self, Status};
use sake_geom::{Point, Size};
use sake_save::Save;
use sake_user32::User;

use crate::cases::Comctl32Case;
use crate::{Comctl32, Next, needs};

mod draw;
mod parts;
mod proc;

pub(crate) use draw::painted;
pub(crate) use proc::status_proc;

const API: &str = "StatusProc";
/// SWP_NOZORDER | SWP_NOACTIVATE。
const PLACING: u32 = 0x0014;

/// comctl32 の状態の帯の関数。
pub(crate) static APIS: [Api; 1] = [api!(Comctl32, "CreateStatusWindowW", create_status_window)];

/// 手続きが呼んだ user32 の関数の後ですること。
#[derive(Clone, Copy, Debug, Save)]
pub enum Stage {
    /// 呼んだ関数の答えを返す (DefWindowProcW と CreateWindowExW)。
    Defaulted,
    /// 親の WM_NOTIFYFORMAT が戻ったので帯を置く。
    Notified(u32),
    /// SetWindowPos が戻ったので 0 を返す。
    Placed,
    /// InvalidateRect が戻ったので、値を返す。
    Invalidated(u32),
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `stage`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests statusbar::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = args.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::Status(stage)) }))
}

/// 帯 `hwnd` の全体を描き直させて、戻ったら `answer` を返す。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: InvalidateRect の呼び出し @test(sake::guests statusshow::the_default_host_matches_windows)
fn invalidate(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, answer: u32) -> Result<Reply, End> {
    user32(ctx, "InvalidateRect", vec![hwnd, 0, 1], Stage::Invalidated(answer))
}

/// ウィンドウ `hwnd` の帯の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests statusbar::the_default_host_matches_windows)
fn held(comctl32: &mut Comctl32, hwnd: u32) -> Result<&mut Status, End> {
    comctl32.statuses.get_mut(&hwnd).ok_or(unsupported(API, Comctl32Case::StatusWindow))
}

/// `CreateStatusWindowW`。
///
/// # 契約
/// - 拒む: WS_CHILD | WS_VISIBLE の他の様式なら `End`
/// - 後: msctls_statusbar32 の子を作り、そのハンドル @test(sake::guests statusbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で作れない
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Flags, Va, Hwnd, Number)) -> Result<Reply, End>)]
fn create_status_window(ctx: &mut Ctx<'_, '_, Comctl32>, (style, text, parent, id): (Flags, Va, Hwnd, Number)) -> Result<Reply, End> {
    if style.0 != status::STYLE {
        return Err(unsupported(API, Comctl32Case::StatusStyle));
    }
    let class = sake_user32::controls::status_atom(&mut ctx.on::<User>())?;
    let args = vec![0, u32::from(class), text.get(), style.0, 0, 0, 0, 0, parent.0, id.0, 0, 0];
    user32(ctx, "CreateWindowExW", args, Stage::Defaulted)
}

/// 長方形の幅と高さ。
///
/// # 契約
/// - 後: 右下のクライアント座標 @test(sake::guests statusbar::the_default_host_matches_windows)
pub(crate) const fn extent(rect: sake_user32::Rect) -> Size<i32> {
    let corner = rect.to_client(Point { x: rect.right, y: rect.bottom });
    Size { width: corner.x, height: corner.y }
}

/// 帯 `hwnd` を親の下の端へ置く。もうそこにあれば何も呼ばない。
///
/// # 契約
/// - 拒む: 状態の無い帯か、親の無い帯なら `End`
/// - 後: SetWindowPos か 0 @test(sake::guests statusbar::the_default_host_matches_windows)
fn settle(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let height = held(ctx.dll_mut(), hwnd)?.height;
    let lost = unsupported(API, Comctl32Case::StatusWindow);
    let window = ctx.under().user.window(hwnd).ok_or(lost.clone())?;
    let (now, family) = (window.window, window.family);
    let sake_user32::Family::Child { parent, .. } = family else {
        return Err(lost);
    };
    let client = ctx.under().user.window(parent.0).ok_or(lost)?.client();
    let seat = status::seat(extent(client), height);
    let target = seat.wrapped(Point { x: client.left, y: client.top });
    if now == target {
        return Ok(Reply::Return(0));
    }
    let [x, y, width, height] = status::placing(seat);
    user32(ctx, "SetWindowPos", vec![hwnd, 0, x, y, width, height, PLACING], Stage::Placed)
}

/// [`user32`] で呼んだ関数が戻った。
///
/// # 契約
/// - 拒む: [`settle`] の拒むものなら `End`
/// - 後: [`Stage`] の通り @test(sake::guests statusbar::the_default_host_matches_windows)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Defaulted => Ok(Reply::Return(result)),
        Stage::Notified(hwnd) => settle(ctx, hwnd),
        Stage::Placed => Ok(Reply::Return(0)),
        Stage::Invalidated(answer) => Ok(Reply::Return(answer)),
    }
}
