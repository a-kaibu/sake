//! 視覚スタイルの指定 (uxtheme の `SetWindowTheme`)。Windows 実機 (CI) の答えは guest/wintheme.golden。
//!
//! 子のウィンドウは、手続きに WM_THEMECHANGED (wParam は -1 で x64 では符号を広げる、lParam は 0x80000001) だけが届き、
//! 最後のエラーは変わらない。アプリの名前があれば、整数のアトムのプロパティを一つ置き、NULL なら外す。題名の欄も大きさを変える
//! 枠も無い子でないウィンドウも同じ (guest/themepop.golden)。題名の欄か枠のあるものは枠の測り直しが続き、空の名前とクラスの並びは
//! OpenThemeData の答えを変える。
//!
//! ウィンドウを持つ user32 の状態を使うので、uxtheme の二つ目の葉の DLL としてここに定める。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;

use crate::User;
use crate::defproc::{WM_STYLECHANGED, WM_STYLECHANGING};
use crate::cases::User32Case;

sake::cases! {
    /// SetWindowTheme の、扱わない使い方。
    ThemeCase {
        FramedWindow = "題名の欄か枠のある子でないウィンドウの SetWindowTheme",
        ClassList = "クラスの並びを指定する SetWindowTheme",
        EmptyName = "空の名前の SetWindowTheme",
        UnreadableName = "読めない名前の SetWindowTheme",
    }
}

sake::win::leaf::leaf!(Uxtheme);

/// この葉の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 視覚スタイルの指定の関数。
static APIS: [Api; 1] = [row!(Uxtheme, "SetWindowTheme", portable set_window_theme, crate::frame::FirstUse::SIZED)];

/// WM_THEMECHANGED。
pub(crate) const WM_THEMECHANGED: u32 = 0x031A;
/// WM_THEMECHANGED の wParam と lParam。
const CHANGED: (u32, u32) = (0xFFFF_FFFF, 0x8000_0001);
/// WS_CHILD。
const WS_CHILD: u32 = 0x4000_0000;
/// WS_CAPTION (WS_BORDER | WS_DLGFRAME) と WS_THICKFRAME。
const FRAMES: u32 = 0x00C4_0000;
/// アプリの名前を指定した印のプロパティの整数のアトム (列挙には番号で現れる。C000 以上は文字列のアトムの範囲)。
const APP_NAME_PROP: u16 = 0xBFF0;
/// 印のプロパティのデータ (実機は 0 でない値)。
const MARKED: u32 = 1;
/// アプリの名前の長さの上限。
const NAME_LIMIT: usize = 260;
/// S_OK。
const S_OK: u32 = 0;
/// E_HANDLE。
const E_HANDLE: u32 = 0x8007_0006;

/// `SetWindowTheme(ウィンドウ, アプリの名前, クラスの並び)`。
///
/// # 契約
/// - 拒む: 題名の欄か枠のある子でないウィンドウ、別のスレッドのウィンドウ、クラスの並び、空か読めないか長すぎる名前は `Unsupported`
/// - 後: ウィンドウでなければ E_HANDLE。他は名前のプロパティを置き換え、手続きへ WM_THEMECHANGED を送り、戻ったら S_OK @test(sake::guests wintheme::the_default_host_matches_windows) @test(sake::guests themepop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, Va)) -> Result<Reply, End>)]
fn set_window_theme(ctx: &mut Ctx<'_, '_, User>, (hwnd, app, ids): (Hwnd, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SetWindowTheme";
    let thread = ctx.thread();
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(Reply::Return(E_HANDLE)) };
    if window.thread != thread {
        return Err(unsupported(API, User32Case::MessageToOtherThreadWindow));
    }
    if window.style & WS_CHILD == 0 && window.style & FRAMES != 0 {
        return Err(unsupported(API, ThemeCase::FramedWindow));
    }
    if ids.get() != 0 {
        return Err(unsupported(API, ThemeCase::ClassList));
    }
    if app.get() != 0 {
        let at = ctx.at();
        let (_, core, env) = ctx.parts();
        let text = match abi::read_wide(core.process, env, app, NAME_LIMIT).or_raise(at)? {
            Ok(Some(text)) => text,
            Ok(None) => return Err(unsupported(API, ThemeCase::UnreadableName)),
            Err(reply) => return Ok(reply),
        };
        if text.units().is_empty() {
            return Err(unsupported(API, ThemeCase::EmptyName));
        }
    }
    mark(ctx, hwnd, app.get() != 0);
    super::api::send(ctx, hwnd, WM_THEMECHANGED, Arg::Value(CHANGED.0), Arg::Value(CHANGED.1), Then::Value(S_OK))
}

/// ウィンドウの手続きの引数 `args` (ウィンドウ、`message`、WPARAM、LPARAM) を、x64 の手続きへ user32 と同じに広げる形にする。
///
/// # 契約
/// - 後: WM_STYLECHANGING・WM_STYLECHANGED の負の WPARAM は符号を広げる形 @test(sake::guests restylechild::the_default_host_matches_windows)。WM_THEMECHANGED の WPARAM の -1 は符号を広げ、LPARAM の 0x80000001 は 0 で広げる形。他はそのまま @test(sake::guests x64wintheme::the_default_host_matches_windows)
#[must_use]
pub fn widened(message: u32, mut args: Vec<Arg>) -> Vec<Arg> {
    if matches!(message, WM_STYLECHANGING | WM_STYLECHANGED) {
        // GWL_STYLE・GWL_EXSTYLE は負の番号で、x64 の手続きには符号を広げて渡る (guest/x64restylechild.golden の high)。
        if let Some(wparam) = args.get_mut(2)
            && let Arg::Value(index @ 0x8000_0000..) = *wparam
        {
            *wparam = Arg::Signed(index);
        }
        return args;
    }
    if message != WM_THEMECHANGED {
        return args;
    }
    if let Some(wparam @ Arg::Value(u32::MAX)) = args.get_mut(2) {
        *wparam = Arg::Signed(u32::MAX);
    }
    if let Some(lparam @ Arg::Signed(0x8000_0001)) = args.get_mut(3) {
        *lparam = Arg::Value(0x8000_0001);
    }
    args
}

/// ウィンドウ `hwnd` のアプリの名前の印のプロパティを、`named` なら置き、他は外す。
///
/// # 契約
/// - 後: 印は一つだけで、`named` のときだけある @test(sake::guests wintheme::the_default_host_matches_windows)
fn mark(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, named: bool) {
    let user = ctx.dll_mut();
    if user.windows.get(&hwnd).is_some() {
        user.props.mark(hwnd, APP_NAME_PROP, named.then_some(MARKED));
    }
}
