//! shell32 が他の DLL とプロセス全体に頼むこと。shell32 の処理の関数が自分の状態 ([`super::Shell32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::win::word::Word;
use sake_user32::User;
use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_shell32_core::dropfiles::calls::AcceptFiles;
use sake_shell32_core::shell::Window;
use sake_ole32::malloc;

use super::Shell32;

/// プロセスにただ一つの IMalloc (ole32 の CoGetMalloc と同じもの、guest/shmalloc.golden の get.co_same)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: ole32 の IMalloc の番地 (無ければ作る) @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Result<u32, End>)]
pub(super) fn the_malloc(ctx: &mut Ctx<'_, '_, Shell32>) -> Result<u32, End> {
    malloc::the_malloc(&mut ctx.base())
}

/// user32 にウィンドウの WS_EX_ACCEPTFILES を合わせさせる (DragAcceptFiles)。
///
/// # 契約
/// - 拒む: [`sake_user32::caption::accept_files`] の拒むもの
/// - 後: ウィンドウの表に無いデスクトップなどは `None`。他は WM_STYLECHANGING・WM_STYLECHANGED を送る列を始める答え @test(sake::guests dragaccept::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, AcceptFiles) -> Result<Option<sake::win::Reply>, End>)]
pub(super) fn accept_files(ctx: &mut Ctx<'_, '_, Shell32>, AcceptFiles { window, accept }: AcceptFiles) -> Result<Option<sake::win::Reply>, End> {
    sake_user32::caption::accept_files(&mut ctx.on::<User>(), window.0, accept)
}

/// 動いているプログラムの番地の幅。
///
/// # 契約
/// - 後: x64 のプログラムなら広い語 @test(sake::guests x64shpaths::the_default_host_matches_windows)
pub(super) const fn word(ctx: &Ctx<'_, '_, Shell32>) -> Word {
    if ctx.view().is_wide() { Word::Wide } else { Word::Narrow }
}

/// このスレッドが COM を初期化しているか (ole32 の状態)。
pub(super) fn com_initialized(ctx: &mut Ctx<'_, '_, Shell32>) -> bool {
    let thread = ctx.thread();
    ctx.base::<sake::win::ole32::Ole32>().dll_mut().co_init.initialized(thread)
}

/// ハンドル `hwnd` の指すもの。
pub(super) fn window(ctx: &mut Ctx<'_, '_, Shell32>, hwnd: Hwnd) -> Window {
    if hwnd.0 == sake_user32::desktop::DESKTOP {
        Window::Desktop
    } else if ctx.under_mut().user.window(hwnd.0).is_some() {
        Window::Alive
    } else {
        Window::Absent
    }
}

/// ゲストのメモリだけを借りるビュー。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Shell32>) -> sake_winapi::guest::Guest<'a> {
    let process = ctx.process();
    sake_winapi::guest::Guest::new(ctx.env(), process)
}
