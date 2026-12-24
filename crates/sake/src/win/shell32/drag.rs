//! ファイルを落とせるようにする (shell32 の `DragAcceptFiles`)。
//!
//! Windows 実機 (guest/dragaccept.golden): ウィンドウの拡張様式の WS_EX_ACCEPTFILES を立てるか下ろす。様式が変わらなくても
//! WM_STYLECHANGING と WM_STYLECHANGED (GWL_EXSTYLE、前と後の拡張様式) を送る。最後のエラーは変えない (WM_STYLECHANGED の
//! 既定の処理がアイコンを尋ねてプロセスで最初に 0 にしたときだけ 0)。

use crate::win::user32::Hwnd;
use crate::win::args::{Bool32};
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::shell32::Shell32;
use crate::win::Reply;

/// ファイルを落とす関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "DragAcceptFiles", typed drag_accept_files, loads ShellMalloc),
];

/// # 契約
/// - 拒む: ウィンドウでないハンドル (Windows で測っていない) は `Unsupported`
/// - 後: 拡張様式の WS_EX_ACCEPTFILES を `accept` が 0 でないかにし、WM_STYLECHANGING・WM_STYLECHANGED を送る列を始める @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Bool32)) -> Result<Reply, End>)]
fn drag_accept_files(ctx: &mut Ctx<'_, '_, Shell32>, (hwnd, accept): (Hwnd, Bool32)) -> Result<Reply, End> {
    match super::needs::accept_files(ctx, hwnd.0, accept.0 != 0)? {
        Some(reply) => Ok(reply),
        None => Err(unsupported("DragAcceptFiles", Shell32Case::DragNoWindow)),
    }
}
