//! 画面の DPI を聞く関数 (`GetDpiForSystem`・`GetDpiForWindow`)。CI の Windows の画面は倍率 100% なので、DPI を意識する
//! 実行ファイルにも意識しないものにも 96 に見える (guest/dpisys.golden)。どちらも、この後の最初の GetSystemMetrics の
//! 最後のエラーを変えない (guest/metricafter.golden)。

use sake::end::End;
use sake::win::{Reply, WinError};
use sake::win::api::Api;
use sake::win::ctx::Ctx;

use crate::{Hwnd, User};

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "GetDpiForSystem", portable get_dpi_for_system, crate::frame::FirstUse::BOTH),
    row!(User32, "GetDpiForWindow", portable get_dpi_for_window, crate::frame::FirstUse::BOTH),
];

/// 倍率 100% の画面の DPI (USER_DEFAULT_SCREEN_DPI)。
const SCREEN_DPI: u32 = 96;

/// `GetDpiForSystem()`。
///
/// # 契約
/// - 後: 96。最後のエラーは変えない @test(sake::guests dpisys::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
const fn get_dpi_for_system(_ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(SCREEN_DPI))
}

/// `GetDpiForWindow(ウィンドウ)`。
///
/// # 契約
/// - 拒む: IsWindow の拒むもの (他のスレッドの既定の IME のウィンドウなど) は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 在るウィンドウ (デスクトップを含む) は 96 で最後のエラーは変えない。他は 0 と ERROR_INVALID_PARAMETER @test(sake::guests dpisys::the_default_host_matches_windows) @test(sake::guests x64dpi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (比べて引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_dpi_for_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if crate::enumerate::exists(ctx, hwnd)? {
        return Ok(Reply::Return(SCREEN_DPI));
    }
    ctx.set_last_error(WinError::INVALID_PARAMETER)?;
    Ok(Reply::Return(0))
}
