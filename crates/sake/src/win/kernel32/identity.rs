//! プロセスとスレッドの番号と、番号から開くスレッド (kernel32 の `GetProcessId`・`GetThreadId`・`OpenThread`)。
//!
//! 測った規則 (guest/procthr.golden の ids と ended): 番号を問うには問う権利のどちらかが要る。開いたハンドルは求めた権利だけを持つ。
//! 終わったスレッドも、ハンドルが残る間は番号から開ける。

use kome::Resource;

use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Object, ThreadRef};
use crate::win::{Reply, state};

use super::settings::own_process;
use super::{Kernel32, needs, priority, settings};

/// 番号の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetProcessId", get_process_id),
    api!(Kernel32, "GetThreadId", get_thread_id),
    api!(Kernel32, "OpenThread", open_thread),
];

/// `GetProcessId(プロセス)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 自分のプロセスの番号で、最後のエラーは変えない。使えないハンドルは [`own_process`] のエラーで 0 @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_process_id(ctx: &mut Ctx<'_, '_, Kernel32>, (process,): (u32,)) -> Result<Reply, End> {
    match own_process(ctx, "GetProcessId", process, settings::QUERY_ANY)? {
        Ok(()) => Ok(Reply::Return(ctx.core().pid)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// `GetThreadId(スレッド)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは `Unsupported`
/// - 後: スレッドの番号 (終わっていても) で、最後のエラーは変えない。使えないハンドルは [`priority::thread_id`] のエラーで 0 @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_thread_id(ctx: &mut Ctx<'_, '_, Kernel32>, (thread,): (u32,)) -> Result<Reply, End> {
    match priority::thread_id(ctx, "GetThreadId", thread, priority::QUERY_ANY)? {
        Ok(id) => Ok(Reply::Return(id)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// `OpenThread(権利, 継承, 番号)`。
///
/// # 契約
/// - 拒む: THREAD_ALL_ACCESS の外の権利と、他のプロセスのスレッドの番号は `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 自分のプロセスの記録のあるスレッドの番号 (下位 2 ビットは見ない) なら、求めた権利のハンドルを返し、最後のエラーを変えない。他の番号は ERROR_INVALID_PARAMETER で NULL @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (access, _inherit, id): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenThread";
    if access & !ThreadRef::ALL_ACCESS != 0 {
        return Err(unsupported(API, Kernel32Case::RightsBeyondAllAccess));
    }
    let id = id & !3;
    if ctx.parts().1.records.open_handle(id).is_none() {
        if needs::foreign_thread(ctx, id) {
            return Err(unsupported(API, Kernel32Case::ThreadId));
        }
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    match ctx.parts().1.handles.insert(Object::Thread(ThreadRef { id, access })) {
        Some(handle) => Ok(Reply::Return(handle.0)),
        None => {
            ctx.parts().1.records.close(id).or(Err(state("開いたばかりのスレッドの記録")))?;
            Err(End::Limit(Resource::HostMemory))
        }
    }
}
