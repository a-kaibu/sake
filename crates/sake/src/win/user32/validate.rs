//! 更新の領域を減らす・尋ねる関数 (user32 の `ValidateRect`・`GetUpdateRect`)。
//!
//! Windows 実機 (808、guest/rawinput.golden の validate.*) で測った: 隠れたウィンドウでも更新の領域が無くても TRUE で、最後の
//! エラーは変えない。GetUpdateRect は更新の領域を囲む矩形を書いて TRUE、無ければ 0 の矩形を書いて FALSE。無いウィンドウの
//! ValidateRect は ERROR_INVALID_WINDOW_HANDLE。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::surface::Area;
use crate::win::user32::{Hwnd, Rect, User, Window};
use crate::win::state;

/// 更新の領域の関数。
pub static APIS: [Api; 2] = [
    api!(User32, "ValidateRect", validate_rect),
    api!(User32, "GetUpdateRect", get_update_rect),
];

/// # 契約
/// - 拒む: NULL と別のスレッドのウィンドウ、子のあるウィンドウ、読めない RECT (Windows で測っていない) は `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。他は矩形 (NULL なら全体) を更新の領域から除いて TRUE。空になれば消去の求めも消える @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn validate_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ValidateRect";
    if hwnd == 0 {
        return Err(unsupported(API, User32Case::ValidateEverything));
    }
    let thread = ctx.thread();
    match ctx.dll().window(hwnd) {
        None => return ctx.fail(WinError::INVALID_WINDOW_HANDLE, FALSE),
        Some(window) if window.thread != thread => return Err(unsupported(API, User32Case::OtherThreadsWindow)),
        Some(window) if !window.children.is_empty() => return Err(unsupported(API, User32Case::UpdateWithChildren)),
        Some(_) => {}
    }
    let cut = if rect == 0 { None } else {
        let given = Rect::from_bytes(abi::read_value::<[u8; 16]>(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(API, User32Case::UnreadableRect)?);
        Some(Area { left: i64::from(given.left), top: i64::from(given.top), right: i64::from(given.right), bottom: i64::from(given.bottom) })
    };
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    match cut {
        None => window.update = crate::win::gdi32::surface::Region::default(),
        Some(area) => window.update.remove(area),
    }
    if window.update.is_empty() {
        window.erase = false;
    }
    Ok(Reply::Return(TRUE))
}

/// 呼んだスレッドのウィンドウ `hwnd`。
///
/// # 契約
/// - 拒む: 無いウィンドウと別のスレッドのウィンドウ (Windows で測っていない) は `api` の `Unsupported`
/// - 後: ウィンドウの状態 @test(sake::guests rawinput::the_default_host_matches_windows) @test(sake::guests caret::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<&Window, End>)]
pub(super) fn own_window<'c>(ctx: &'c Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<&'c Window, End> {
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != ctx.thread() {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    Ok(window)
}

/// # 契約
/// - 拒む: 無いウィンドウと別のスレッドのウィンドウ、子のあるウィンドウ、消去の求め (bErase)、NULL か書けない RECT (Windows で測っていない) は `End`
/// - 後: 更新の領域を囲む矩形 (無ければ 0 の矩形) を書いて、領域があれば TRUE @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_update_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, out, erase): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetUpdateRect";
    if erase != 0 {
        return Err(unsupported(API, User32Case::UpdateRectErase));
    }
    let window = own_window(ctx, API, hwnd)?;
    if !window.children.is_empty() {
        return Err(unsupported(API, User32Case::UpdateWithChildren));
    }
    let bounds = window.update.bounds();
    let side = |value: i64| i32::try_from(value).map_err(|_| state("クライアントの外の更新の領域"));
    let rect = match bounds {
        None => Rect { left: 0, top: 0, right: 0, bottom: 0 },
        Some(area) => Rect { left: side(area.left)?, top: side(area.top)?, right: side(area.right)?, bottom: side(area.bottom)? },
    };
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &rect.bytes()).or_unsupported(API, User32Case::UnwritableRect)?;
    Ok(Reply::Return(if bounds.is_some() { TRUE } else { FALSE }))
}
