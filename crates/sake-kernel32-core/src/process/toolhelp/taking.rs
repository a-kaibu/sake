//! プロセスとモジュールの一覧の写しを作る kernel32 の `CreateToolhelp32Snapshot`。
//!
//! 写しは作ったときの一覧で、後から変わらない。写しごとに次に返す位置を持つ (guest/toolhelp.golden)。モジュールの並びは
//! EnumProcessModules と同じで先頭は実行ファイル (guest/toolmod.golden)。
//!
//! sake の中で動いているプロセスは、どの Windows 10 以後にもある番号 0 の `[System Process]`・番号 4 の `System`・`Registry` と、
//! 実行ファイルである。実行ファイルを起こしたプロセスは終わっていて一覧に無い (Windows でも親の番号のプロセスは在るとは限らない)。

#[cfg(test)]
mod tests;

use kome::Resource;
use sake_winapi::args::{Flags, Handle, ProcessNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::calls::{Walking, broken};
use super::{Loaded, Running, contents};
use crate::cases::Kernel32Case;
use crate::codepage::ansi;
use crate::handles::Object;
use crate::sessions::{REGISTRY_PROCESS, SYSTEM_PROCESS};
use crate::thread::affinity::PROCESSORS;

/// 普通の優先度のプロセスのスレッドの基本の優先度。
const NORMAL_PRIORITY: u32 = 8;
/// 失敗の値 (INVALID_HANDLE_VALUE)。
const FAILED: u32 = u32::MAX;
/// MZ の見出しの、PE の見出しの位置の欄。
const PE_AT: u32 = 0x3C;
/// PE の見出しの、SizeOfImage の欄。
const IMAGE_SIZE_AT: u32 = 0x50;

/// 終わっていないプロセスの一つ。
#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    /// プロセス ID。
    pub pid: u32,
    /// 起こしたプロセスのプロセス ID。
    pub parent: u32,
    /// スレッドの数。
    pub threads: usize,
    /// 優先度 (種類の基の値)。
    pub priority: u32,
    /// 実行ファイルのファイルの名前。
    pub name: &'a str,
}

/// 写しを作る関数の触る所。
pub trait Taking: Walking {
    /// 終わっていないプロセスの、プロセス ID の順の一覧。
    fn members(&self) -> Vec<Member<'_>>;

    /// このプロセスに読み込まれているモジュールの基底 (先頭は実行ファイル)。
    ///
    /// # Errors
    /// 測っていない組の読み込んだ DLL は扱わない使い方。
    fn bases(&mut self) -> Result<Vec<u32>, Halt>;

    /// 基底 `base` のモジュールの、Windows が覚えているパス (ANSI) と参照の数。測っていなければ `None`。
    fn module(&self, base: u32) -> Option<(&[u8], u32)>;

    /// `object` を指す新しいハンドル。ハンドルが尽きれば `None`。
    fn insert(&mut self, object: Object) -> Option<Handle>;
}

/// 今のプロセスの一覧 (番号の順)。
fn running(state: &dyn Taking) -> Result<Vec<Running>, Halt> {
    let mut processes = vec![
        // 番号 0 のスレッドはプロセッサごとに一つ。
        Running { id: 0, threads: PROCESSORS.count_ones(), parent: 0, priority: 0, name: b"[System Process]".to_vec() },
        Running { id: SYSTEM_PROCESS, threads: 1, parent: 0, priority: NORMAL_PRIORITY, name: b"System".to_vec() },
        Running { id: REGISTRY_PROCESS, threads: 1, parent: SYSTEM_PROCESS, priority: NORMAL_PRIORITY, name: b"Registry".to_vec() },
    ];
    for member in state.members() {
        let units: Vec<u16> = member.name.encode_utf16().collect();
        let name = ansi(&units, state.code_page()).ok_or(Halt::Refused(Kernel32Case::ExeNameNotInAnsiTable.into()))?;
        let threads = u32::try_from(member.threads).map_err(|_| broken("スレッドの数"))?;
        processes.push(Running { id: member.pid, threads, parent: member.parent, priority: member.priority, name });
    }
    Ok(processes)
}

/// 基底 `base` のイメージの見出しの SizeOfImage。
///
/// # Errors
/// 見出しを読めないとき。
pub fn image_size(guest: &mut Guest<'_>, base: Va) -> Result<u32, Halt> {
    let [header] = guest.words::<1>(base.wrapping_add(PE_AT))?;
    let [size] = guest.words::<1>(base.wrapping_add(header).wrapping_add(IMAGE_SIZE_AT))?;
    Ok(size)
}

/// 今のモジュールの一覧。
fn loaded(state: &mut dyn Taking) -> Result<Vec<Loaded>, Halt> {
    let mut modules = Vec::new();
    for base in state.bases()? {
        let size = image_size(&mut state.guest(), Va::new(base)).or_fault()?.map_err(|_| broken("モジュールの見出しを読めない"))?;
        let (path, usage) = state.module(base).ok_or(Halt::Refused(Kernel32Case::ModulePathUnmeasured.into()))?;
        modules.push(Loaded { base, size, path: path.to_vec(), usage });
    }
    Ok(modules)
}

/// `CreateToolhelp32Snapshot(旗, プロセスの番号)`。
///
/// # 契約
/// - 拒む: [`contents`] の拒む旗と、他の動いているプロセスのモジュール、測っていないモジュールのパス、ANSI にできない実行ファイルの名前は扱わない使い方。ハンドルが尽きれば資源の限り
/// - 後: 求めた一覧の写しのハンドル。モジュールを求めて番号が 0 でも自分でもない (動いていない) なら INVALID_HANDLE_VALUE と ERROR_INVALID_PARAMETER。プロセスの一覧だけなら番号の引数は見ない @test(a_snapshot_holds_what_was_asked) @test(sake::guests toolhelp::the_default_host_matches_windows) @test(sake::guests toolmod::the_default_host_matches_windows) @test(sake::guests childsnap::the_default_host_matches_windows)
/// - 失敗: 変えうる 状態 — 鍵を進めた後でハンドルが尽きる
///
/// # Errors
/// 上の拒むもの。
pub fn create_snapshot(state: &mut dyn Taking, (flags, process): (Flags, ProcessNumber)) -> Result<Answer, Halt> {
    let wanted = contents(flags.0).ok_or(Halt::Refused(Kernel32Case::SnapshotFlags.into()))?;
    if wanted.modules && process.0 != 0 && process.0 != state.pid() {
        if state.members().iter().any(|member| member.pid == process.0) {
            return Err(Halt::Refused(Kernel32Case::OtherProcessModules.into()));
        }
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FAILED));
    }
    let processes = if wanted.processes { running(state)? } else { Vec::new() };
    let modules = if wanted.modules { loaded(state)? } else { Vec::new() };
    let key = state.snapshots().take(processes, modules).ok_or(broken("写しの鍵の番号"))?;
    Ok(Answer::new(state.insert(Object::Snapshot(key)).ok_or(Halt::Exhausted(Resource::HostMemory))?.0))
}
