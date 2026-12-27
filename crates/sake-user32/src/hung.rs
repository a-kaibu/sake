//! 応えないウィンドウの判定 (user32 の `IsHungAppWindow`)。
//!
//! Windows 実機 (guest/hungwin.golden) で測った規則: ウィンドウのスレッドが、列を最後に読んでから 5 秒を過ぎれば TRUE。列に何かが
//! 残るかも、ウィンドウが見えるかも関わらない。
//! - 列を読むのは GetMessageA と PeekMessageA (空でも、取り除かなくても)、WaitMessage と MsgWaitForMultipleObjects の始まりと終わり。
//!   一度も読んでいなければ、列を作ったときから数える。SendMessageA・PostMessageA・DefWindowProcA は数えない。
//! - 列を待っている間 (GetMessageA・WaitMessage・MsgWaitForMultipleObjects) は、何秒でも FALSE。
//! - デスクトップは FALSE (guest/deskinfo.golden)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。他は最後のエラーを変えない。

use sake::win::args::Hwnd;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::User;
pub use sake_user32_core::hung::Read;

/// 応えないウィンドウの関数。
pub static APIS: [Api; 1] = [row!(User32, "IsHungAppWindow", is_hung_app_window)];


/// # 契約
/// - 拒む: 境界を出ずに答える PeekMessageA の後で最後に読んだ時が分からなければ `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: ウィンドウのスレッドが応えないか ([`Read::hung`])。デスクトップは FALSE。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests hungwin::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_hung_app_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if hwnd.0 == super::desktop::DESKTOP {
        return Ok(Reply::Return(FALSE));
    }
    let thread = match super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => window.thread,
        Err(reply) => return Ok(reply),
    };
    let queue = ctx.dll().queues.get(&thread).ok_or(state("ウィンドウのスレッドの列が無い"))?;
    let hung = queue.read.hung(ctx.now()).ok_or(unsupported("IsHungAppWindow", User32Case::HungAfterQuietPeeks))?;
    Ok(Reply::Return(u32::from(hung)))
}
