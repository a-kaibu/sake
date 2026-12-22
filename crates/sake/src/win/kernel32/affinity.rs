//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetThreadAffinityMask`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクは覚えて返すだけ。
//! 開けるプロセスは自分だけ。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::priority::{Aimed, aimed};
use crate::win::{Reply, state};
use crate::end::End;
use kome::Resource;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// CPU の割り当ての関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "OpenProcess", open_process),
    api!(Kernel32, "GetProcessAffinityMask", get_process_affinity_mask),
    api!(Kernel32, "SetThreadAffinityMask", set_thread_affinity_mask),
];

/// プロセスとシステムの CPU のマスク (Windows 実機の 4 つの CPU。guest/affinity.golden の `ask.pseudo` の process と system)。
pub(in crate::win) const PROCESSORS: u32 = 0xF;

/// プロセスの権利のすべて (PROCESS_ALL_ACCESS)。
pub(super) const ALL_ACCESS: u32 = 0x001F_FFFF;
/// PROCESS_QUERY_INFORMATION。
const QUERY_INFORMATION: u32 = 0x400;

/// # 契約
/// - 拒む: PROCESS_ALL_ACCESS の外の権利と、スレッドの ID を渡されたら `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 自分のプロセスの ID なら 権利と継承の印を覚えたハンドルを返し、最後のエラーを変えない。他の ID (0 を含む) は ERROR_INVALID_PARAMETER で NULL (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_process(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, id): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenProcess";
    if access & !ALL_ACCESS != 0 {
        return Err(unsupported(API, Kernel32Case::RightsBeyondAllAccess));
    }
    if ctx.core().threads.values().any(|thread| thread.id == id) {
        return Err(unsupported(API, Kernel32Case::ThreadId));
    }
    if id != ctx.core().pid {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let handle = ctx.parts().1.handles.insert(Object::Process(access)).ok_or(End::Limit(Resource::HostMemory))?;
    ctx.parts().1.handles.set_inherited(handle, inherit != 0);
    Ok(Reply::Return(handle.0))
}

/// ハンドルの指すもの `object` が、マスクを問えるプロセスか。
///
/// # 契約
/// - 拒む: PROCESS_QUERY_INFORMATION の無いプロセスと、他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション) は Windows で測っていない
/// - 後: 権利のあるプロセスなら真、他のものと無いハンドルは偽 @kani(queried_processes)
const fn queried(object: Option<Object>) -> Result<bool, Kernel32Case> {
    match object {
        Some(Object::Process(access)) => if access & QUERY_INFORMATION != 0 { Ok(true) } else { Err(Kernel32Case::WithoutQueryInformation) },
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Event(_) | Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_)) | None => Ok(false),
    }
}

/// # 契約
/// - 拒む: PROCESS_QUERY_INFORMATION の無いプロセスのハンドル、レジストリのキーのハンドル、書けない出力先なら `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドルか開いたプロセスのハンドルなら、プロセスとシステムのマスク (ともに [`PROCESSORS`]) を書いて TRUE で最後のエラーを変えない。他のハンドル (スレッドの疑似ハンドル・閉じたハンドルを含む) は ERROR_INVALID_HANDLE で FALSE、出力先は書かない (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一つ目のマスクを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, process_out, system_out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetProcessAffinityMask";
    if handle != CURRENT_PROCESS {
        let process = queried(ctx.core().handles.get(Handle(handle))).map_err(|case| unsupported(API, case))?;
        if !process {
            return ctx.fail(WinError::INVALID_HANDLE, FALSE);
        }
    }
    abi::write_u32(ctx.process(), ctx.env(), Va::new(process_out), PROCESSORS)
        .and_then(|()| abi::write_u32(ctx.process(), ctx.env(), Va::new(system_out), PROCESSORS))
        .or_unsupported(API, Kernel32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 終わったスレッド、スレッドでないハンドルに割り当てられないマスク、現在のプロセスの疑似ハンドル、レジストリのキーのハンドルなら `Unsupported`。スレッドの状態が無ければ内部の不変条件の違反
/// - 後: 動いているスレッド (止まっているもの・自分の疑似ハンドルを含む) に [`PROCESSORS`] の中の 0 でないマスクなら、前のマスク (始めは [`PROCESSORS`]) を返して覚え、最後のエラーを変えない。0 か外のビットを含むマスクは ERROR_INVALID_PARAMETER で 0 (マスクは変えない)。スレッドでないハンドルは ERROR_INVALID_HANDLE で 0 (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_thread_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetThreadAffinityMask";
    let allowed = mask != 0 && mask & !PROCESSORS == 0;
    match aimed(ctx, API, handle)? {
        Aimed::Live(_) if !allowed => ctx.fail(WinError::INVALID_PARAMETER, 0),
        Aimed::Live(thread) => {
            let state = ctx.parts().1.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
            let previous = state.affinity;
            state.affinity = mask;
            Ok(Reply::Return(previous))
        }
        Aimed::Exited => Err(unsupported(API, Kernel32Case::EndedThread)),
        Aimed::NotThread if !allowed => Err(unsupported(API, Kernel32Case::MaskForNonThread)),
        Aimed::NotThread => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests {
    use super::PROCESSORS;

    /// 見せる CPU のマスクは、Windows 実機で問うたマスクと同じ。
    #[test]
    fn processors_are_the_measured_mask() {
        let golden = include_str!("../../../../../guest/affinity.golden");
        let line = golden.lines().find(|line| line.starts_with("ask.pseudo=")).unwrap_or_default();
        let expected = format!("process={PROCESSORS:#010x} system={PROCESSORS:#010x}");
        assert!(line.contains(&expected), "{line}");
    }
}
