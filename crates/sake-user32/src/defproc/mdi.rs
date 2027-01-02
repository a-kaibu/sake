//! MDI の手続きの既定の関数。Windows 実機 (guest/mdiproc.golden): MDI クライアントが NULL の DefFrameProc と、MDI
//! クライアントの子でないウィンドウの DefMDIChildProc は、DefWindowProc と同じ。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::MessageNumber;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::win::ctx::Ctx;

use crate::cases::User32Case;
use super::{def_window_proc_row_a, def_window_proc_row_w};
use crate::{Family, Hwnd, User};

/// WM_NEXTMENU。DefWindowProc は 0 を返す (guest/mdiproc.golden)。
pub(super) use sake_user32_core::wm::WM_NEXTMENU;

/// 関数の表。
pub static APIS: [Api; 4] = [
    row!(User32, "DefFrameProcA", portable frame_a),
    row!(User32, "DefFrameProcW", portable frame_w),
    row!(User32, "DefMDIChildProcA", portable child_a),
    row!(User32, "DefMDIChildProcW", portable child_w),
];

/// DefWindowProc の引数。
type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);

/// 既定の手続きの呼び出し。
type Procedure = fn(&mut Ctx<'_, '_, User>, Args) -> Result<Reply, End>;

/// MDI クライアント `client` の枠のウィンドウの手続き。
///
/// # 契約
/// - 拒む: NULL でない MDI クライアントは `End`
/// - 後: `procedure` の答え @test(sake::guests mdiproc::the_default_host_matches_windows)
fn frame(ctx: &mut Ctx<'_, '_, User>, procedure: Procedure, client: Hwnd, args: Args) -> Result<Reply, End> {
    if client.0 != 0 {
        return Err(unsupported("DefFrameProcA", User32Case::MdiHierarchy));
    }
    procedure(ctx, args)
}

/// MDI の子の手続き。
///
/// # 契約
/// - 拒む: 子のウィンドウは `End`
/// - 後: `procedure` の答え @test(sake::guests mdiproc::the_default_host_matches_windows)
fn child(ctx: &mut Ctx<'_, '_, User>, procedure: Procedure, args: Args) -> Result<Reply, End> {
    if ctx.dll().window(args.0.0).is_some_and(|window| matches!(window.family, Family::Child { .. })) {
        return Err(unsupported("DefMDIChildProcA", User32Case::MdiHierarchy));
    }
    procedure(ctx, args)
}

fn frame_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, client, message, wparam, lparam): (Hwnd, Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Result<Reply, End> {
    frame(ctx, def_window_proc_row_a, client, (hwnd, message, wparam, lparam))
}

fn frame_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, client, message, wparam, lparam): (Hwnd, Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Result<Reply, End> {
    frame(ctx, def_window_proc_row_w, client, (hwnd, message, wparam, lparam))
}

fn child_a(ctx: &mut Ctx<'_, '_, User>, args: Args) -> Result<Reply, End> {
    child(ctx, def_window_proc_row_a, args)
}

fn child_w(ctx: &mut Ctx<'_, '_, User>, args: Args) -> Result<Reply, End> {
    child(ctx, def_window_proc_row_w, args)
}
