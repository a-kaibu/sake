//! プロセスの一覧の写し (kernel32 の `CreateToolhelp32Snapshot`・`Process32First`・`Process32Next` と W 版)。モジュールの一覧は
//! [`modules`]。
//!
//! 写しは作ったときの一覧で、後から変わらない。写しごとに次に返す位置を持つ (guest/toolhelp.golden)。
//!
//! sake の中で動いているプロセスは、どの Windows 10 以後にもある番号 0 の `[System Process]`・番号 4 の `System`・`Registry` と、
//! 実行ファイルである。実行ファイルを起こしたプロセスは終わっていて一覧に無い (Windows でも親の番号のプロセスは在るとは限らない)。

pub(crate) mod modules;

use sake_kernel32_core::process::toolhelp::{Running, calls, contents};
use sake::win::kernel32::walking::walking;
use sake::win::args::{Flags, ProcessNumber};
use sake::win::error::WinError;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::handles::Object;
use sake::win::kernel32::codepage::ansi;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::state;

/// プロセスの一覧の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "CreateToolhelp32Snapshot", portable create_snapshot),
    api!(Kernel32, "Process32First", narrow pure(walking) calls::process32_first),
    api!(Kernel32, "Process32Next", narrow pure(walking) calls::process32_next),
    api!(Kernel32, "Process32FirstW", narrow pure(walking) calls::process32_first_wide),
    api!(Kernel32, "Process32NextW", narrow pure(walking) calls::process32_next_wide),
];

/// `System` の番号。
pub const SYSTEM_ID: u32 = sake_kernel32_core::sessions::SYSTEM_PROCESS;
/// `Registry` の番号。
pub const REGISTRY_ID: u32 = sake_kernel32_core::sessions::REGISTRY_PROCESS;
/// 普通の優先度のプロセスのスレッドの基本の優先度。
const NORMAL_PRIORITY: u32 = 8;

/// 今のプロセスの一覧 (番号の順)。
///
/// # 契約
/// - 拒む: 実行ファイルの名前を ANSI にできなければ `Unsupported`
/// - 後: `[System Process]`・`System`・`Registry` と、終わっていない各々のプロセス (スレッドの数は今あるもの、優先度は種類のもの、親は起こしたプロセス) @test(sake::guests childsnap::the_default_host_matches_windows)
fn running(ctx: &Ctx<'_, '_, Kernel32>) -> Result<Vec<Running>, End> {
    let mut processes = vec![
        // 番号 0 のスレッドはプロセッサごとに一つ。
        Running { id: 0, threads: sake::win::kernel32::affinity::PROCESSORS.count_ones(), parent: 0, priority: 0, name: b"[System Process]".to_vec() },
        Running { id: SYSTEM_ID, threads: 1, parent: 0, priority: NORMAL_PRIORITY, name: b"System".to_vec() },
        Running { id: REGISTRY_ID, threads: 1, parent: SYSTEM_ID, priority: NORMAL_PRIORITY, name: b"Registry".to_vec() },
    ];
    for member in needs::running_processes(ctx) {
        let units: Vec<u16> = member.name.encode_utf16().collect();
        let name = ansi(&units, ctx.core().code_page).ok_or(unsupported("CreateToolhelp32Snapshot", Kernel32Case::ExeNameNotInAnsiTable))?;
        let threads = u32::try_from(member.threads).map_err(|_| state("スレッドの数"))?;
        processes.push(Running { id: member.pid, threads, parent: member.parent, priority: member.priority, name });
    }
    Ok(processes)
}

/// # 契約
/// - 拒む: [`contents`] の拒む旗と、他の動いているプロセスのモジュールは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 求めた一覧の写しのハンドル。モジュールを求めて番号が 0 でも自分でもない (動いていない) なら INVALID_HANDLE_VALUE と ERROR_INVALID_PARAMETER。プロセスの一覧だけなら番号の引数は見ない @test(sake::guests toolhelp::the_default_host_matches_windows) @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鍵を進めた後でハンドルが尽きる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, ProcessNumber)) -> Result<Reply, End>)]
fn create_snapshot(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, process): (Flags, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "CreateToolhelp32Snapshot";
    let Some(wanted) = contents(flags.0) else {
        return Err(unsupported(API, Kernel32Case::SnapshotFlags));
    };
    if wanted.modules && process.0 != 0 && process.0 != ctx.core().pid {
        if needs::running_processes(ctx).iter().any(|member| member.pid == process.0) {
            return Err(unsupported(API, Kernel32Case::OtherProcessModules));
        }
        return ctx.fail(WinError::INVALID_PARAMETER, u32::MAX);
    }
    let processes = if wanted.processes { running(ctx)? } else { Vec::new() };
    let modules = if wanted.modules { modules::loaded(ctx, API)? } else { Vec::new() };
    let key = ctx.dll_mut().snapshots.take(processes, modules).ok_or(state("写しの鍵の番号"))?;
    let handle = ctx.parts().1.handles.insert(Object::Snapshot(key)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(Reply::Return(handle.0))
}
