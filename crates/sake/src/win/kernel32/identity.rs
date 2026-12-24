//! プロセスとスレッドの番号と、番号から開くスレッド (kernel32 の `GetProcessId`・`GetThreadId`・`OpenThread`)。
//!
//! 測った規則 (guest/procthr.golden の ids と ended): 番号を問うには問う権利のどちらかが要る。開いたハンドルは求めた権利だけを持つ。
//! 終わったスレッドも、ハンドルが残る間は番号から開ける。

use crate::win::args::{AccessMask, Bool32, ThreadNumber};
use crate::win::handles::Handle;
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
    api!(Kernel32, "GetProcessId", typed get_process_id),
    api!(Kernel32, "GetThreadId", typed get_thread_id),
    api!(Kernel32, "OpenThread", typed open_thread),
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn get_process_id(ctx: &mut Ctx<'_, '_, Kernel32>, (process,): (Handle,)) -> Result<Reply, End> {
    match own_process(ctx, "GetProcessId", process.0, settings::QUERY_ANY)? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn get_thread_id(ctx: &mut Ctx<'_, '_, Kernel32>, (thread,): (Handle,)) -> Result<Reply, End> {
    match priority::thread_id(ctx, "GetThreadId", thread.0, priority::QUERY_ANY)? {
        Ok(id) => Ok(Reply::Return(id)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// 渡された番号 `id` が指すプロセスかスレッドの番号。
///
/// # 契約
/// - 後: `id` の下位 2 ビットを 0 にした 4 の倍数 @kani(ids_are_multiples_of_four) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) const fn numbered(id: u32) -> u32 {
    id & !3
}

/// `OpenThread(権利, 継承, 番号)`。
///
/// # 契約
/// - 拒む: THREAD_ALL_ACCESS の外の権利と、他のプロセスのスレッドの番号は `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 自分のプロセスの記録のあるスレッドの番号 (下位 2 ビットは見ない) なら、求めた権利のハンドルを返し、最後のエラーを変えない。権利が 0 なら ERROR_ACCESS_DENIED、他の番号は ERROR_INVALID_PARAMETER で NULL @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, ThreadNumber)) -> Result<Reply, End>)]
fn open_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (access, _inherit, id): (AccessMask, Bool32, ThreadNumber)) -> Result<Reply, End> {
    const API: &str = "OpenThread";
    if access.0 & !ThreadRef::ALL_ACCESS != 0 {
        return Err(unsupported(API, Kernel32Case::RightsBeyondAllAccess));
    }
    if access.0 == 0 {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    let id = numbered(id.0);
    if ctx.core().records.exit(id).is_none() {
        if needs::foreign_thread(ctx, id) {
            return Err(unsupported(API, Kernel32Case::ThreadId));
        }
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let Some(handle) = ctx.parts().1.handles.insert(Object::Thread(ThreadRef { id, access: access.0 })) else {
        return Err(End::Limit(Resource::HostMemory));
    };
    ctx.parts().1.records.open_handle(id).ok_or(state("開いたスレッドの記録が無い"))?;
    Ok(Reply::Return(handle.0))
}

#[cfg(kani)]
mod proofs;
