//! CallWindowProcA と CallWindowProcW。

use super::super::api::procedure_args;
use super::super::{Encoding, Hwnd};
use crate::cases::User32Case;
use crate::wintext::converts;
use crate::User;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;

/// CallWindowProcA が呼ぶ番地: 手続き `proc` (`wide` は W で登録したクラスの手続きか)。
///
/// # 契約
/// - 拒む: NULL は `NullWindowProc`、W のクラスの手続きは `WideClass` (どちらも Windows で測っていない) @kani(user_window_proc_target)
/// - 後: 他は `proc` そのもの @test(sake::guests ovlstatic::the_default_host_matches_windows) @kani(user_window_proc_target)
pub(crate) const fn window_proc_target(proc: u32, wide: bool) -> Result<u32, User32Case> {
    if proc == 0 {
        return Err(User32Case::NullWindowProc);
    }
    if wide {
        return Err(User32Case::WideClass);
    }
    Ok(proc)
}

/// # 契約
/// - 拒む: NULL の手続き、W で登録したクラスの手続き (文字の変換を測っていない) なら `End`
/// - 後: 手続き `proc` を (hwnd, message, wparam, lparam) で呼び、その値を返す。ウィンドウを確かめず、最後のエラーを変えない (Windows 実機 guest/ovlstatic.golden の after) @test(sake::guests ovlstatic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn call_window_proc_a(ctx: &mut Ctx<'_, '_, User>, (proc, hwnd, message, wparam, lparam): (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    const API: &str = "CallWindowProcA";
    let wide = ctx.dll().local.classes.values().any(|class| class.proc_addr == proc.get() && matches!(class.encoding, Encoding::Wide));
    let target = window_proc_target(proc.get(), wide).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Call(Callback { target, args: procedure_args(hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0)), then: Then::Result }))
}

/// `proc` が、UTF-16 のウィンドウ `hwnd` 自身のクラスの手続きか。W のダイアログの中のシステムのコントロールの手続きは、文字の
/// 文字種をウィンドウから取るので、変換せずに呼べる。
///
/// # 契約
/// - 後: ウィンドウの文字種が UTF-16 でクラスの手続きが `proc` なら真 @test(sake::guests sheetwide::the_default_host_matches_windows)
fn aware_of_wide(user: &User, hwnd: Hwnd, proc: Va) -> bool {
    let class = user.windows.get(&hwnd).and_then(|window| user.local.classes.get(&window.atom));
    matches!(user.encoding(hwnd), Some(Encoding::Wide)) && class.is_some_and(|class| class.proc_addr == proc.get())
}

/// # 契約
/// - 拒む: NULL の手続き、A で登録したクラスの手続き ([`aware_of_wide`] のものの他) へ中身の変わるメッセージ ([`converts`]、変換を測っていない) を渡すなら `End`
/// - 後: 手続き `proc` を (hwnd, message, wparam, lparam) で呼び、その値を返す。最後のエラーを変えない (guest/wideclass.golden の call) @test(sake::guests wideclass::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn call_window_proc_w(ctx: &mut Ctx<'_, '_, User>, (proc, hwnd, message, wparam, lparam): (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    const API: &str = "CallWindowProcW";
    if proc.get() == 0 {
        return Err(unsupported(API, User32Case::NullWindowProc));
    }
    if converts(message, sake::win::portable::MessageWparam(u64::from(wparam.0)))
        && !aware_of_wide(ctx.dll(), hwnd, proc)
        && ctx.dll().local.classes.values().any(|class| class.proc_addr == proc.get() && matches!(class.encoding, Encoding::Ansi))
    {
        return Err(unsupported(API, User32Case::OtherEncodingText));
    }
    Ok(Reply::Call(Callback { target: proc.get(), args: procedure_args(hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0)), then: Then::Result }))
}
