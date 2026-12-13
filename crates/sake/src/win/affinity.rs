//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetThreadAffinityMask`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクは覚えて返すだけ。
//! 開けるプロセスは自分だけ。

use super::api::{Api, At, CURRENT_PROCESS, FALSE, TRUE, api, unsupported};
use super::error::WinError;
use super::handles::{Handle, Object};
use super::priority::{Aimed, aimed};
use super::{Env, Reply, Windows, state};
use crate::end::End;
use kome::Resource;

/// CPU の割り当ての関数。
pub static APIS: [Api; 3] = [
    api!("kernel32", "OpenProcess", open_process, 3),
    api!("kernel32", "GetProcessAffinityMask", get_process_affinity_mask, 3),
    api!("kernel32", "SetThreadAffinityMask", set_thread_affinity_mask, 2),
];

/// プロセスとシステムの CPU のマスク (Windows 実機の 4 つの CPU。guest/affinity.golden の `ask.pseudo` の process と system)。
pub(super) const PROCESSORS: u32 = 0xF;

/// プロセスの権利のすべて (PROCESS_ALL_ACCESS)。
const ALL_ACCESS: u32 = 0x001F_FFFF;
/// PROCESS_QUERY_INFORMATION。
const QUERY_INFORMATION: u32 = 0x400;

/// # 契約
/// - 前: なし
/// - 拒む: PROCESS_ALL_ACCESS の外の権利と、スレッドの ID を渡されたら `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 自分のプロセスの ID なら (継承の指定に関わらず) 権利を覚えたハンドルを返し、最後のエラーを変えない。他の ID (0 を含む) は ERROR_INVALID_PARAMETER で NULL (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn open_process(win: &mut Windows, env: &mut Env<'_>, at: At, [access, _inherit, id]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "OpenProcess";
    if access & !ALL_ACCESS != 0 {
        return Err(unsupported(API, "PROCESS_ALL_ACCESS の外の権利"));
    }
    if win.threads.values().any(|thread| thread.id == id) {
        return Err(unsupported(API, "スレッドの ID"));
    }
    if id != super::PROCESS_ID {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let handle = win.handles.insert(Object::Process(access)).ok_or(End::Limit(Resource::HostMemory))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: PROCESS_QUERY_INFORMATION の無いプロセスのハンドル、レジストリのキーのハンドル、書けない出力先なら `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドルか開いたプロセスのハンドルなら、プロセスとシステムのマスク (ともに [`PROCESSORS`]) を書いて TRUE で最後のエラーを変えない。他のハンドル (スレッドの疑似ハンドル・閉じたハンドルを含む) は ERROR_INVALID_HANDLE で FALSE、出力先は書かない (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 一つ目のマスクを書いた後で止まる
fn get_process_affinity_mask(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, process_out, system_out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetProcessAffinityMask";
    if handle != CURRENT_PROCESS {
        match win.handles.get(Handle(handle)) {
            Some(Object::Process(access)) if access & QUERY_INFORMATION != 0 => {}
            Some(Object::Process(_)) => return Err(unsupported(API, "PROCESS_QUERY_INFORMATION の無いハンドル")),
            // 実機はレジストリのキーを表に無いハンドルと同じく ERROR_INVALID_HANDLE で失敗させる (membad プローブのキーの型混線)。
            Some(Object::Event(_) | Object::File(_) | Object::Device | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..)) | None => {
                return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
            }
        }
    }
    // 実機は出力を検証しない — NULL・読み取り専用のどれでも access violation (membad プローブの affinity.*)。
    // 書き込みはプロセスのマスクから先。
    if let Err(reply) = crate::win::api::write_guest(win, env, at, process_out, &PROCESSORS.to_le_bytes())? {
        return Ok(reply);
    }
    if let Err(reply) = crate::win::api::write_guest(win, env, at, system_out, &PROCESSORS.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 終わったスレッド、スレッドでないハンドルに割り当てられないマスク、現在のプロセスの疑似ハンドル、レジストリのキーのハンドルなら `Unsupported`。スレッドの状態が無ければ内部の不変条件の違反
/// - 後: 動いているスレッド (止まっているもの・自分の疑似ハンドルを含む) に [`PROCESSORS`] の中の 0 でないマスクなら、前のマスク (始めは [`PROCESSORS`]) を返して覚え、最後のエラーを変えない。0 か外のビットを含むマスクは ERROR_INVALID_PARAMETER で 0 (マスクは変えない)。スレッドでないハンドルは ERROR_INVALID_HANDLE で 0 (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn set_thread_affinity_mask(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, mask]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SetThreadAffinityMask";
    let allowed = mask != 0 && mask & !PROCESSORS == 0;
    match aimed(win, API, at, handle)? {
        Aimed::Live(_) if !allowed => win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0),
        Aimed::Live(thread) => {
            let state = win.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
            let previous = state.affinity;
            state.affinity = mask;
            Ok(Reply::Return(previous))
        }
        Aimed::Exited => Err(unsupported(API, "終わったスレッド")),
        Aimed::NotThread if !allowed => Err(unsupported(API, "スレッドでないハンドルに割り当てられないマスク")),
        Aimed::NotThread => win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::PROCESSORS;

    /// 見せる CPU のマスクは、Windows 実機で問うたマスクと同じ。
    #[test]
    fn processors_are_the_measured_mask() {
        let golden = include_str!("../../../../guest/affinity.golden");
        let line = golden.lines().find(|line| line.starts_with("ask.pseudo=")).unwrap_or_default();
        let expected = format!("process={PROCESSORS:#010x} system={PROCESSORS:#010x}");
        assert!(line.contains(&expected), "{line}");
    }
}
