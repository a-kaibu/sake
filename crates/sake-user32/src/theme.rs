//! 視覚スタイルの指定 (uxtheme の `SetWindowTheme`)。Windows 実機 (CI) の答えは guest/wintheme.golden。
//!
//! 子のウィンドウは、手続きに WM_THEMECHANGED (wParam は 32 ビットの -1、lParam は 0x80000001) だけが届き、最後のエラーは
//! 変わらない。子でないウィンドウは枠の測り直しが続き、空の名前は OpenThemeData の答えを変える。
//!
//! ウィンドウを持つ user32 の状態を使うので、uxtheme の二つ目の葉の DLL としてここに定める。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::{Api, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;

use crate::User;
use crate::cases::User32Case;

sake::cases! {
    /// SetWindowTheme の、扱わない使い方。
    ThemeCase {
        FramedWindow = "子でないウィンドウの SetWindowTheme",
        EmptyName = "空の名前の SetWindowTheme",
        UnreadableName = "読めない名前の SetWindowTheme",
    }
}

sake::win::leaf::leaf!(Uxtheme);

/// この葉の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 視覚スタイルの指定の関数。
static APIS: [Api; 1] = [row!(Uxtheme, "SetWindowTheme", portable set_window_theme)];

/// WM_THEMECHANGED。
pub(crate) const WM_THEMECHANGED: u32 = 0x031A;
/// WM_THEMECHANGED の wParam と lParam。
const CHANGED: (u32, u32) = (0xFFFF_FFFF, 0x8000_0001);
/// WS_CHILD。
const WS_CHILD: u32 = 0x4000_0000;
/// S_OK。
const S_OK: u32 = 0;
/// E_HANDLE。
const E_HANDLE: u32 = 0x8007_0006;

/// `SetWindowTheme(ウィンドウ, アプリの名前, クラスの並び)`。
///
/// # 契約
/// - 拒む: 子でないウィンドウ、別のスレッドのウィンドウ、空の名前、読めない名前は `Unsupported`
/// - 後: ウィンドウでなければ E_HANDLE。他は手続きへ WM_THEMECHANGED を送り、戻ったら S_OK @test(sake::guests wintheme::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, Va)) -> Result<Reply, End>)]
fn set_window_theme(ctx: &mut Ctx<'_, '_, User>, (hwnd, app, ids): (Hwnd, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SetWindowTheme";
    let thread = ctx.thread();
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(Reply::Return(E_HANDLE)) };
    if window.thread != thread {
        return Err(unsupported(API, User32Case::MessageToOtherThreadWindow));
    }
    if window.style & WS_CHILD == 0 {
        return Err(unsupported(API, ThemeCase::FramedWindow));
    }
    for name in [app, ids] {
        if name.get() == 0 {
            continue;
        }
        let first = abi::read_vec(ctx.core().process, ctx.env(), name, 2).ok().ok_or_else(|| unsupported(API, ThemeCase::UnreadableName))?;
        if first.iter().all(|byte| *byte == 0) {
            return Err(unsupported(API, ThemeCase::EmptyName));
        }
    }
    super::api::send(ctx, hwnd, WM_THEMECHANGED, Arg::Value(CHANGED.0), Arg::Value(CHANGED.1), Then::Value(S_OK))
}
