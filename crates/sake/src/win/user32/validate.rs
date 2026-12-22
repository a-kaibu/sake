//! 更新の領域を減らす関数 (user32 の `ValidateRect`)。
//!
//! Windows 実機 (808、guest/rawinput.golden の validate.*) で測った: 隠れたウィンドウでも更新の領域が無くても TRUE で、最後の
//! エラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::surface::Area;
use crate::win::user32::{Hwnd, Rect, User, Window};
use crate::win::state;

/// 更新の領域の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "ValidateRect", validate_rect),
];

/// # 契約
/// - 拒む: NULL と別のスレッドのウィンドウ、子のあるウィンドウ、読めない RECT (Windows で測っていない) は `End`
/// - 後: 無いウィンドウは [`super::imewnd::missing`] で FALSE。他は矩形 (NULL なら全体) を更新の領域から除いて TRUE。空になれば消去の求めも消える @test(sake::guests rawinput::the_default_host_matches_windows)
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
        None => return super::imewnd::missing(ctx, hwnd, FALSE),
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
