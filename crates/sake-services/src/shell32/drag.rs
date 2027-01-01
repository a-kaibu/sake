//! ファイルを落とす (shell32 の `DragAcceptFiles`) と、落とされた一覧を読む (`DragQueryFileA`・`W`、`DragQueryPoint`、
//! `DragFinish`)。一覧の読み方は [`sake_shell32_core::dropfiles`]。
//!
//! Windows 実機 (guest/dragaccept.golden): DragAcceptFiles はウィンドウの拡張様式の WS_EX_ACCEPTFILES を立てるか下ろす。ウィンドウでないハンドルは ERROR_INVALID_WINDOW_HANDLE (guest/dragbad.golden)。様式が
//! 変わらなくても WM_STYLECHANGING と WM_STYLECHANGED (GWL_EXSTYLE、前と後の拡張様式) を送る。最後のエラーは変えない
//! (WM_STYLECHANGED の既定の処理がアイコンを尋ねてプロセスで最初に 0 にしたときだけ 0)。
//!
//! 一覧を読む関数は GlobalLock と GlobalUnlock で挟むので、動かせるブロックの一覧では最後のエラーが 0 になる
//! (guest/dropfiles.golden)。

mod query;

use sake::win::args::Hwnd;
use sake::win::args::{Bool32};
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use crate::shell32::Shell32;
use sake::win::Reply;

/// ファイルを落とす関数。
pub static APIS: [Api; 5] = [
    api!(Shell32, "DragAcceptFiles", portable drag_accept_files, loads ShellMalloc),
    api!(Shell32, "DragQueryFileA", portable query::drag_query_file_a, loads ShellMalloc),
    api!(Shell32, "DragQueryFileW", portable query::drag_query_file_w, loads ShellMalloc),
    api!(Shell32, "DragQueryPoint", portable query::drag_query_point, loads ShellMalloc),
    api!(Shell32, "DragFinish", portable query::drag_finish, loads ShellMalloc),
];

/// # 契約
/// - 拒む: ウィンドウの表に無いデスクトップなど (Windows で測っていない) は `Unsupported`
/// - 後: 拡張様式の WS_EX_ACCEPTFILES を `accept` が 0 でないかにし、WM_STYLECHANGING・WM_STYLECHANGED を送る列を始める @test(sake::guests dragaccept::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Bool32)) -> Result<Reply, End>)]
fn drag_accept_files(ctx: &mut Ctx<'_, '_, Shell32>, (hwnd, accept): (Hwnd, Bool32)) -> Result<Reply, End> {
    match super::needs::accept_files(ctx, hwnd.0, accept.0 != 0)? {
        Some(reply) => Ok(reply),
        None => Err(unsupported("DragAcceptFiles", Shell32Case::DragNoWindow)),
    }
}
