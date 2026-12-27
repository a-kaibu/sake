//! 視覚スタイルの指定 (uxtheme の `SetWindowTheme`)。Windows 実機 (CI) の答えは guest/wintheme.golden。
//!
//! ウィンドウを持つ user32 の状態を使うので、uxtheme の二つ目の葉の DLL としてここに定める。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;

use crate::User;
use crate::cases::User32Case;

sake::win::leaf::leaf!(Uxtheme);

/// この葉の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 視覚スタイルの指定の関数。
static APIS: [Api; 1] = [row!(Uxtheme, "SetWindowTheme", portable set_window_theme)];

/// WM_THEMECHANGED。
pub(crate) const WM_THEMECHANGED: u32 = 0x031A;
/// S_OK。
const S_OK: u32 = 0;
/// E_HANDLE。
const E_HANDLE: u32 = 0x8007_0006;

/// `SetWindowTheme(ウィンドウ, アプリの名前, クラスの並び)`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウは `Unsupported`
/// - 後: ウィンドウでなければ E_HANDLE。他は手続きへ WM_THEMECHANGED を送り、戻ったら S_OK @test(sake::guests wintheme::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, Va)) -> Result<Reply, End>)]
fn set_window_theme(ctx: &mut Ctx<'_, '_, User>, (hwnd, _app, _ids): (Hwnd, Va, Va)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(Reply::Return(E_HANDLE)) };
    if window.thread != thread {
        return Err(unsupported("SetWindowTheme", User32Case::MessageToOtherThreadWindow));
    }
    super::api::send(ctx, hwnd, WM_THEMECHANGED, Arg::Value(0), Arg::Value(0), Then::Value(S_OK))
}
