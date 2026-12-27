//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

#[cfg(kani)]
mod proofs;

use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api};
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::Reply;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::close::close;

/// CloseHandle。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "CloseHandle", portable close_handle),
];

/// 現在のプロセスか現在のスレッドの疑似ハンドル (CloseHandle は何もせずに TRUE)。
///
/// # 契約
/// - 後: 0xFFFFFFFF と 0xFFFFFFFE だけが真 (guest/sysmisc.golden の close.current_process・close.current_thread) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(close_pseudo_handles)
///
/// 篩型で絞らない: 語はどの値でも (二つの値と比べるだけ)
const fn current_pseudo(handle: u32) -> bool {
    handle == CURRENT_PROCESS || handle == CURRENT_THREAD
}

/// 現在のプロセスとスレッドの疑似ハンドルは何もせずに TRUE で、最後のエラーは変えない (guest/sysmisc.golden の close.current_process・close.current_thread)。他はハンドルを消し、ファイルは閉じて外れた錠を待つスレッドに掛け、イベントとセマフォは放し、待機可能タイマはタイマと合図を放し、写像は名前空間の数を減らして使われなくなれば実体を放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。無いハンドルなら ERROR_INVALID_HANDLE で FALSE。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
pub fn close_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    if current_pseudo(handle.0) {
        return Ok(Reply::Return(TRUE));
    }
    let Some(object) = ctx.core().handles.get(handle) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    close(ctx, handle, object)?;
    Ok(Reply::Return(TRUE))
}
